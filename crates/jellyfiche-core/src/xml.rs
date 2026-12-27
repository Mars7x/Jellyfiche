//! XML read a bit at a time, however long it is.
use crate::reading::Source;
use quick_xml::{Reader, escape::resolve_predefined_entity, events::Event};
use std::{
    borrow::Cow,
    io::{self, BufRead, BufReader, Read},
    ops::ControlFlow,
};

pub(crate) enum Bit<'a> {
    /// What it's called, without where the name is from, and what it's given.
    Open(&'a str, &'a [(String, String)]),
    Close(&'a str),
    /// Some of the text, which can come in several: an `&amp;` is one by itself.
    Text(&'a str),
}

/// The most that's read of any part, unpacked.
const MOST: u64 = 256 << 20;

/// Gives `each` what's in it, until it has had enough.
pub(crate) fn walk(
    input: impl BufRead,
    mut each: impl FnMut(Bit) -> ControlFlow<()>,
) -> io::Result<()> {
    let mut reader = Reader::from_reader(input);
    reader.config_mut().expand_empty_elements = true;
    // An `&` left as it is reads as itself.
    reader.config_mut().allow_dangling_amp = true;
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        let event = reader.read_event_into(&mut buffer);
        let goes_on = match event.map_err(io::Error::other)? {
            Event::Start(tag) => {
                // Unchecked for being given twice: that takes longer the more there are.
                let mut given = tag.attributes();
                let given = given
                    .with_checks(false)
                    .filter_map(Result::ok)
                    .map(|given| {
                        let value = quick_xml::escape::unescape(&given.value)
                            .map_or_else(|_| given.value.to_string(), |value| value.into_owned());
                        (given.key.local_name().as_ref().to_owned(), value)
                    });
                let given: Vec<_> = given.collect();
                each(Bit::Open(tag.local_name().as_ref(), &given))
            }
            Event::End(tag) => each(Bit::Close(tag.local_name().as_ref())),
            Event::Text(text) => each(Bit::Text(&text)),
            Event::GeneralRef(name) => match name.resolve_char_ref() {
                Ok(Some(letter)) => each(Bit::Text(letter.encode_utf8(&mut [0; 4]))),
                Ok(None) => each(Bit::Text(resolve_predefined_entity(&name).unwrap_or(""))),
                // No letter has that number: as it's written.
                Err(_) => each(Bit::Text(&format!("&{};", &*name))),
            },
            Event::CData(text) => each(Bit::Text(&text)),
            Event::Eof => return Ok(()),
            _ => ControlFlow::Continue(()),
        };
        if goes_on.is_break() {
            return Ok(());
        }
    }
}
/// What one that's opened is given by a name.
pub(crate) fn given<'a>(all: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = all.iter().find(|(named, _)| named == name);
    found.map(|(_, value)| value.as_str())
}

/// A document that's an archive of parts.
pub(crate) struct Parts(zip::ZipArchive<BufReader<Box<dyn Source>>>);
impl Parts {
    pub(crate) fn open(input: Box<dyn Source>) -> io::Result<Self> {
        let mut file = BufReader::new(input);
        crate::extract::zip_budget(&mut file)?;
        let parts = zip::ZipArchive::new(file).map_err(io::Error::other)?;
        Ok(Parts(parts))
    }
    pub(crate) fn names(&self) -> impl Iterator<Item = Cow<'_, str>> {
        self.0.file_names().filter_map(Result::ok)
    }
    pub(crate) fn walk(
        &mut self,
        name: &str,
        each: impl FnMut(Bit) -> ControlFlow<()>,
    ) -> io::Result<()> {
        let part = self.0.by_name(name).map_err(io::Error::other)?;
        walk(BufReader::new(part.take(MOST)), each)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(xml: &str) -> String {
        let mut all = String::new();
        walk(xml.as_bytes(), |bit| {
            if let Bit::Text(more) = bit {
                all.push_str(more);
            }
            ControlFlow::Continue(())
        })
        .unwrap();
        all
    }

    #[test]
    fn letters_written_by_name_or_number_are_kept() {
        assert_eq!(text("<t>Salt &amp; sea &lt;3</t>"), "Salt & sea <3");
        assert_eq!(
            text("<t>caf&#233; &#x2014; tea</t>"),
            "caf\u{e9} \u{2014} tea"
        );
        assert_eq!(text("<t><![CDATA[a & b]]></t>"), "a & b");
    }

    #[test]
    fn what_should_not_be_there_loses_nothing_else() {
        assert_eq!(text("<t>R & D, 1 &unknown;2 &#0;3</t>"), "R & D, 1 2 &#0;3");
    }

    #[test]
    fn what_a_tag_is_given_is_read_the_same() {
        let mut seen = None;
        walk(r#"<x:a w:v="a &amp; b"/>"#.as_bytes(), |bit| {
            if let Bit::Open(name, all) = bit {
                seen = Some((name.to_owned(), given(all, "v").map(str::to_owned)));
            }
            ControlFlow::Continue(())
        })
        .unwrap();
        assert_eq!(seen, Some(("a".into(), Some("a & b".into()))));
    }
}
