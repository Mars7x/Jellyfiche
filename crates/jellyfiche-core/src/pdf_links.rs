//! The links on a PDF's page: where each is, and where it leads.
use crate::pdf_text::{Area, sound};
use hayro::hayro_syntax::{
    Pdf,
    object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, String as Text},
    page::Page,
};
use hayro::{hayro_interpret::TransformExt, kurbo};
use std::collections::HashMap;

/// More links than any real page has, and more named places than any PDF.
const LINKS: usize = 5_000;
const NAMED: usize = 200_000;
/// How deep the names may be put into groups.
const DEEP: usize = 32;
/// The longest address.
const LONGEST: usize = 8 << 10;

/// Where a link leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Leads {
    /// To an address on the web, or one to write to.
    Web(String),
    /// To a page of the same PDF, and how far down it in points, if it says.
    Page(usize, Option<f32>),
}
/// A link, and what it covers in points from the page's top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub area: Area,
    pub leads: Leads,
}

/// An address that's safe to hand to the desktop. A PDF can name programs and
/// files on this computer too, and those are never opened.
fn web(address: &str) -> Option<String> {
    let address = address.trim();
    let plain = |c: char| !c.is_control() && !c.is_whitespace();
    if address.len() > LONGEST || !address.chars().all(plain) {
        return None;
    }
    let starts = |with: &str| {
        let start = address.get(..with.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(with)) && address.len() > with.len()
    };
    if ["https://", "http://", "mailto:"].into_iter().any(starts) {
        return Some(address.to_owned());
    }
    starts("www.").then(|| format!("https://{address}"))
}

/// Finds the links of one PDF.
pub(crate) struct Finder<'a> {
    pdf: &'a Pdf,
    /// Which page each page's object is.
    pages: HashMap<ObjectIdentifier, usize>,
    /// The places the PDF gives names to, once one's asked for.
    named: Option<HashMap<Vec<u8>, Object<'a>>>,
}
impl<'a> Finder<'a> {
    pub(crate) fn new(pdf: &'a Pdf) -> Self {
        let pages = pdf.pages().iter().enumerate();
        Finder {
            pdf,
            pages: pages
                .filter_map(|(at, page)| Some((page.raw().obj_id()?, at)))
                .collect(),
            named: None,
        }
    }
    pub(crate) fn links(&mut self, page: &Page<'a>) -> Vec<Link> {
        let Some(notes) = page.raw().get::<Array>("Annots") else {
            return vec![];
        };
        notes
            .filter_iter::<Dict>()
            .take(LINKS)
            .filter_map(|note| self.link(page, &note))
            .collect()
    }
    fn link(&mut self, page: &Page<'a>, note: &Dict<'a>) -> Option<Link> {
        let hidden = note.get::<i32>("F").is_some_and(|flags| flags & 2 != 0);
        if hidden || note.get::<Name>("Subtype")?.as_str() != "Link" {
            return None;
        }
        let mut edges = note.get::<Array>("Rect")?.filter_iter::<f32>();
        let mut edge = || edges.next().map(f64::from);
        let there = kurbo::Rect::new(edge()?, edge()?, edge()?, edge()?).abs();
        let there = page
            .initial_transform(true)
            .to_kurbo()
            .transform_rect_bbox(there);
        let area = sound(Area {
            left: there.x0 as f32,
            top: there.y0 as f32,
            right: there.x1 as f32,
            bottom: there.y1 as f32,
        })?;
        let leads = match note.get::<Dict>("A") {
            Some(does) => match does.get::<Name>("S")?.as_str() {
                "URI" => {
                    let address = does.get::<Text>("URI")?;
                    Leads::Web(web(&String::from_utf8_lossy(address.as_bytes()))?)
                }
                "GoTo" => self.place(does.get("D")?, 0)?,
                _ => return None,
            },
            None => self.place(note.get("Dest")?, 0)?,
        };
        Some(Link { area, leads })
    }
    /// The page a place in the PDF is on, whichever way it's given.
    fn place(&mut self, place: Object<'a>, deep: usize) -> Option<Leads> {
        if deep > 4 {
            return None;
        }
        let name = match place {
            Object::Array(place) => return self.spot(&place),
            Object::Dict(place) => return self.place(place.get("D")?, deep + 1),
            Object::Name(name) => name.as_ref().to_vec(),
            Object::String(name) => name.as_bytes().to_vec(),
            _ => return None,
        };
        let pdf = self.pdf;
        let named = self.named.get_or_insert_with(|| named(pdf));
        let place = named.get(&name)?.clone();
        self.place(place, deep + 1)
    }
    /// `[page /XYZ left top zoom]` and its kin.
    fn spot(&self, place: &Array<'a>) -> Option<Leads> {
        let at = match place.raw_iter().next()? {
            MaybeRef::Ref(page) => *self.pages.get(&page.into())?,
            MaybeRef::NotRef(page) => usize::try_from(page.into_i32()?).ok()?,
        };
        let page = self.pdf.pages().get(at)?;
        let mut rest = place.iter::<Object>().skip(1);
        let kind = rest.next().and_then(Object::into_name);
        let mut rest = rest.map(|edge| edge.into_f32().map(f64::from));
        let (left, top) = match kind.as_ref().map(|kind| kind.as_str()) {
            Some("XYZ") => (rest.next().flatten(), rest.next().flatten()),
            Some("FitH" | "FitBH") => (None, rest.next().flatten()),
            Some("FitR") => (rest.next().flatten(), rest.nth(2).flatten()),
            _ => (None, None),
        };
        let down = top.map(|top| {
            let spot = kurbo::Point::new(left.unwrap_or(0.), top);
            (page.initial_transform(true).to_kurbo() * spot).y as f32
        });
        Some(Leads::Page(at, down.filter(|down| down.is_finite())))
    }
}
/// Every place a PDF gives a name to.
fn named(pdf: &Pdf) -> HashMap<Vec<u8>, Object<'_>> {
    let mut found = HashMap::new();
    let xref = pdf.xref();
    let Some(root) = xref.get::<Dict>(xref.root_id()) else {
        return found;
    };
    // As the oldest PDFs have them.
    if let Some(places) = root.get::<Dict>("Dests") {
        for name in places.keys().take(NAMED) {
            if let Some(place) = places.get::<Object>(&name) {
                found.insert(name.as_ref().to_vec(), place);
            }
        }
    }
    let groups = root.get::<Dict>("Names").and_then(|all| all.get("Dests"));
    let mut waiting: Vec<(Dict, usize)> = groups.into_iter().map(|group| (group, 0)).collect();
    // One that goes round in a circle ends too.
    let mut looked = 0;
    while let Some((group, deep)) = waiting.pop() {
        looked += 1;
        if looked > NAMED || found.len() > NAMED {
            break;
        }
        if let Some(pairs) = group.get::<Array>("Names") {
            let mut pairs = pairs.iter::<Object>();
            while let (Some(name), Some(place)) = (pairs.next(), pairs.next()) {
                if let Object::String(name) = name {
                    found.insert(name.as_bytes().to_vec(), place);
                }
            }
        }
        if deep < DEEP
            && let Some(more) = group.get::<Array>("Kids")
        {
            waiting.extend(more.filter_iter::<Dict>().map(|group| (group, deep + 1)));
        }
    }
    found
}

/// As the worker sends them.
#[cfg(not(target_os = "ios"))]
pub(crate) fn to_bytes(links: &[Link]) -> Vec<u8> {
    let mut bytes = vec![];
    for Link { area, leads } in links {
        for edge in [area.left, area.top, area.right, area.bottom] {
            bytes.extend(edge.to_le_bytes());
        }
        match leads {
            Leads::Web(address) => {
                bytes.push(0);
                bytes.extend((address.len() as u16).to_le_bytes());
                bytes.extend(address.as_bytes());
            }
            Leads::Page(page, down) => {
                bytes.push(1);
                bytes.extend((*page as u32).to_le_bytes());
                bytes.extend(down.unwrap_or(f32::NAN).to_le_bytes());
            }
        }
    }
    bytes
}
/// What the worker sent, if it makes sense for a PDF of `pages` pages.
#[cfg(not(target_os = "ios"))]
pub(crate) fn from_bytes(mut bytes: &[u8], pages: usize) -> Option<Vec<Link>> {
    let mut found = vec![];
    while !bytes.is_empty() {
        let (edges, rest) = bytes.split_first_chunk::<16>()?;
        let (four, _) = edges.as_chunks::<4>();
        let edge = |at: usize| f32::from_le_bytes(four[at]);
        let area = sound(Area {
            left: edge(0),
            top: edge(1),
            right: edge(2),
            bottom: edge(3),
        })?;
        let (kind, rest) = rest.split_first()?;
        let leads;
        (leads, bytes) = match kind {
            0 => {
                let (length, rest) = rest.split_first_chunk::<2>()?;
                let length = u16::from_le_bytes(*length);
                let (address, rest) = rest.split_at_checked(length.into())?;
                (Leads::Web(web(std::str::from_utf8(address).ok()?)?), rest)
            }
            1 => {
                let (page, rest) = rest.split_first_chunk::<4>()?;
                let (down, rest) = rest.split_first_chunk::<4>()?;
                let page = u32::from_le_bytes(*page) as usize;
                let down = f32::from_le_bytes(*down);
                if page >= pages {
                    return None;
                }
                (
                    Leads::Page(page, Some(down).filter(|d| d.is_finite())),
                    rest,
                )
            }
            _ => return None,
        };
        found.push(Link { area, leads });
    }
    Some(found)
}
/// The most bytes a page's links may take.
#[cfg(not(target_os = "ios"))]
pub(crate) const MOST: usize = LINKS * (16 + 1 + 2 + LONGEST + 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_are_followed() {
        for right in ["https://a.ca/b?c#d", "HTTP://a.ca", "mailto:a@b.ca"] {
            assert_eq!(web(right).as_deref(), Some(right));
        }
        assert_eq!(web(" www.a.ca ").as_deref(), Some("https://www.a.ca"));
        for wrong in [
            "",
            "https://",
            "file:///etc/passwd",
            "javascript:x",
            "smb://a/b",
            "notes.pdf",
            "https://a.ca/\nb",
            "https://a b.ca",
        ] {
            assert_eq!(web(wrong), None, "{wrong}");
        }
    }
    #[test]
    fn only_what_makes_sense_is_taken_from_the_worker() {
        let area = Area {
            left: 1.,
            top: 2.,
            right: 3.,
            bottom: 4.,
        };
        let link = |leads| Link { area, leads };
        let links = [
            link(Leads::Web("https://a.ca/é".into())),
            link(Leads::Page(3, Some(20.))),
            link(Leads::Page(0, None)),
        ];
        let bytes = to_bytes(&links);
        assert_eq!(from_bytes(&bytes, 4).as_deref(), Some(&links[..]));
        assert_eq!(from_bytes(&bytes, 3), None, "there's no such page");
        for cut in 1..bytes.len() {
            assert!(from_bytes(&bytes[..cut], 4).is_none_or(|less| less.len() < 3));
        }
        let program = [link(Leads::Web("file:///bin/sh".into()))];
        assert_eq!(from_bytes(&to_bytes(&program), 4), None);
    }
}
