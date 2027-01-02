//! What's in an archive or a folder, row by row, and a spreadsheet, cell by
//! cell. However long, only the rows in view are drawn.
use super::{BLUE, Content, HEADER, Lines, MARGIN, QuickView, Room, dark, down};
use crate::{Cmd, design::icon, view::Scroll};
#[cfg(not(target_os = "ios"))]
use jellyfiche_core::{
    inside::{self, Inside},
    names,
    reading::{self, Reading},
};
use jellyfiche_core::{
    names::volume_size,
    values::{self as sheets, Sheet},
};
use skaera::widgets::style::radius;
use skaera::widgets::{Button, ButtonSize, Style, Toggle, ToggleGroup};
use skaera::{
    AnyElement, Context, FontWeight, RenderImage, SharedString, StyledText, div, prelude::*, px,
    white,
};
use std::{ops::Range, path::Path, sync::Arc};

/// How tall a row is, for a pointer and for a finger, and how wide they get.
const ROW: (f32, f32) = (36., 44.);
const WIDEST: f32 = 720.;
/// How far in what's in a folder is.
const IN: f32 = 20.;
/// What's kept clear at the foot, for the button over it.
const FOOT: f32 = 88.;
/// A cell's narrowest and widest, and what a letter takes.
const CELL: (f32, f32) = (64., 340.);
const LETTER: f32 = 8.;
const PAD: f32 = 12.;
/// How many rows say how wide a column is.
const TELL: usize = 500;

/// Archives' and folders' rows.
pub(crate) struct Rows {
    rows: Vec<Row>,
    more: bool,
}
struct Row {
    name: SharedString,
    icon: &'static str,
    depth: usize,
    size: Option<String>,
}
#[cfg(not(target_os = "ios"))]
impl Rows {
    fn new(inside: Inside) -> Self {
        let rows = inside.rows.into_iter().map(|row| {
            let key = crate::file_types::type_key(row.name.as_ref());
            Row {
                icon: match row.directory {
                    true => "folder",
                    false => crate::file_types::icon(&key),
                },
                name: names::label(row.name.as_ref()).into(),
                depth: row.depth,
                size: row.size.map(volume_size),
            }
        });
        Rows {
            rows: rows.collect(),
            more: inside.more,
        }
    }
}

/// A spreadsheet's sheets.
pub(crate) struct Table {
    sheets: Vec<Sheet>,
    /// How wide each one's columns are.
    widths: Vec<Vec<f32>>,
    /// The one that shows.
    at: usize,
    /// How far along it's been moved.
    across: f32,
    /// Fingers are moving it along: no other file comes until they lift.
    along: bool,
}
impl Table {
    fn new(sheets: Vec<Sheet>) -> Self {
        let widths = sheets.iter().map(|sheet| {
            let columns = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
            let mut widths = vec![CELL.0; columns];
            for row in sheet.rows.iter().take(TELL) {
                for (width, words) in widths.iter_mut().zip(row) {
                    let letters = words.chars().count() as f32;
                    *width = width.max((letters * LETTER + 2. * PAD).min(CELL.1));
                }
            }
            widths
        });
        Table {
            widths: widths.collect(),
            sheets,
            at: 0,
            across: 0.,
            along: false,
        }
    }
    fn sheet(&self) -> &Sheet {
        &self.sheets[self.at]
    }
    fn width(&self) -> f32 {
        self.widths[self.at].iter().sum()
    }
    /// How far along there is to go.
    fn over(&self, room: Room, scale: f32) -> f32 {
        (self.width() * scale + 2. * MARGIN - room.width).max(0.)
    }
    /// Its first row names the columns: words in every cell, over more rows.
    fn headed(&self) -> bool {
        let rows = &self.sheet().rows;
        rows.len() > 1
            && !rows[0].is_empty()
            && rows[0]
                .iter()
                .all(|cell| !cell.is_empty() && !is_number(cell))
    }
}
fn is_number(cell: &str) -> bool {
    let cell = cell.trim().trim_end_matches('%');
    cell.starts_with(|first: char| first.is_ascii_digit() || matches!(first, '-' | '+' | '.'))
        && cell.replace(',', "").parse::<f64>().is_ok()
}

/// What's made of a file away from the window.
pub(super) enum Made {
    Rows(Box<Rows>),
    Table(Box<Table>),
    Text(Box<Lines>),
    Picture(image::RgbaImage),
    Package(String, String, String),
    Nothing(&'static str, String),
}
impl From<Made> for Content {
    fn from(made: Made) -> Self {
        match made {
            Made::Rows(rows) => Content::Rows(rows),
            Made::Table(table) => Content::Table(table),
            Made::Text(text) => Content::Text(text),
            Made::Picture(pixels) => {
                let frame = image::Frame::new(pixels);
                Content::Picture(Arc::new(RenderImage::new([frame])))
            }
            Made::Package(name, about, version) => Content::Package(name, about, version),
            Made::Nothing(title, why) => Content::Nothing(title, why),
        }
    }
}

/// What a file turns out to have, if it's one of these; looked for away from
/// the window.
pub(super) fn read(path: &Path, directory: bool) -> Option<Made> {
    #[cfg(target_os = "ios")]
    if directory {
        return None;
    }
    let name = path.file_name()?;
    let key = crate::file_types::type_key(name);
    #[cfg(not(target_os = "ios"))]
    let nothing = |why: &str| Made::Nothing("No preview", why.to_owned());
    #[cfg(not(target_os = "ios"))]
    if directory {
        return Some(match inside::folder(path) {
            Ok(inside) if inside.rows.is_empty() => Made::Nothing("Folder is empty", String::new()),
            Ok(inside) => Made::Rows(Box::new(Rows::new(inside))),
            Err(error) => nothing(&error.to_string()),
        });
    }
    if matches!(&*key, "CSV" | "TSV") {
        let sheet = sheets::values(&crate::quick_text(path).ok()?.0);
        return (!sheet.rows.is_empty()).then(|| Made::Table(Box::new(Table::new(vec![sheet]))));
    }
    #[cfg(target_os = "ios")]
    return None;
    #[cfg(not(target_os = "ios"))]
    let read = if !reading::reads(path) {
        return None;
    } else if cfg!(test) {
        reading::read_here(path).ok()?
    } else {
        reading::read("/proc/self/exe".as_ref(), path).ok()?
    };
    #[cfg(not(target_os = "ios"))]
    match read {
        Reading::Sheets(sheets) => {
            let filled = sheets.iter().any(|sheet| !sheet.rows.is_empty());
            filled.then(|| Made::Table(Box::new(Table::new(sheets))))
        }
        Reading::Words(text, cut) => (!text.is_empty()).then(|| {
            let mut lines = Lines::new(&text, cut);
            lines.prose = true;
            Made::Text(Box::new(lines))
        }),
        Reading::Model(picture) => Some(Made::Picture(picture)),
        Reading::Package(package) => {
            let size = std::fs::metadata(path).map_or(0, |about| about.len());
            let version = format!("Version {}, {}", line(&package.version), volume_size(size));
            Some(Made::Package(
                line(&package.name),
                line(&package.about),
                version,
            ))
        }
        Reading::Inside(inside) => {
            (!inside.rows.is_empty()).then(|| Made::Rows(Box::new(Rows::new(inside))))
        }
    }
}
/// What a file says of itself, short enough for a line, and with nothing in it
/// that turns the words round it about.
fn line(words: &str) -> String {
    let plain = words.chars().filter(|letter| {
        !letter.is_control() && !matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    });
    plain.take(200).collect()
}
/// What's said of a file that can't be shown: its type and how large it is.
pub(super) fn plainly(path: &Path, kind: &str) -> String {
    let size = std::fs::metadata(path).map(|about| volume_size(about.len()));
    size.map_or_else(|_| kind.to_owned(), |size| format!("{kind}, {size}"))
}

impl Content {
    /// How many rows there are to look through, and what one says.
    pub(crate) fn rows(&self) -> Option<usize> {
        match self {
            Content::Rows(rows) => Some(rows.rows.len()),
            Content::Table(table) => Some(table.sheet().rows.len()),
            _ => None,
        }
    }
    pub(super) fn row(&self, at: usize) -> SharedString {
        match self {
            Content::Rows(rows) => rows.rows[at].name.clone(),
            Content::Table(table) => table.sheet().rows[at].join("\t").into(),
            _ => Default::default(),
        }
    }
}

impl QuickView {
    /// How tall a row is, zoomed by `scale`.
    pub(super) fn row_height(&self, scale: f32) -> f32 {
        let tall = if self.touch { ROW.1 } else { ROW.0 };
        (tall * scale * self.room.scale).round() / self.room.scale
    }
    /// The rows in view, and a little past it.
    fn near(&self, scroll: &Scroll, tall: f32, count: usize) -> Range<usize> {
        let step = (self.room.height / 4.).max(1.);
        scroll
            .handle
            .offset_as(move |at| (f32::from(at.y) / step).round() as i32);
        let from = down(scroll) - HEADER;
        let past = self.room.height / 2.;
        let first = ((from - past) / tall).floor().max(0.) as usize;
        let last = ((from + self.room.height + past) / tall).ceil().max(0.) as usize;
        first.min(count)..last.min(count)
    }
    /// All of it in a place that scrolls, and what's over its foot.
    fn scrolled(
        &self,
        scroll: &Scroll,
        height: f32,
        rows: Vec<AnyElement>,
        over: Option<AnyElement>,
        style: &Style,
    ) -> AnyElement {
        div()
            .size_full()
            .relative()
            .child(
                scroll
                    .attach(div().id("quick-rows"))
                    .size_full()
                    .overflow_x_hidden()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(HEADER + height + FOOT))
                            .text_color(style.text)
                            .children(rows),
                    ),
            )
            .children(
                scroll
                    .bar
                    .overlay(scroll.handle.clone(), "quick-scrollbar", style),
            )
            .children(over.map(|over| {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(20.))
                    .flex()
                    .justify_center()
                    .child(over)
            }))
            .into_any_element()
    }
    /// A button over the foot that does what's most wanted with a file.
    /// `shows`, it's on the file shown, rather than one beside it.
    pub(super) fn does(
        &self,
        label: &'static str,
        cmd: Cmd,
        shows: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = Button::new("quick-does")
            .label(label)
            .size(ButtonSize::Large)
            .touch(self.touch)
            .on_click(cx.listener(move |view, _, w, cx| view.send(cmd.clone(), w, cx)))
            .build(&dark(cx))
            .debug_selector(|| "quick-does".into());
        self.ring_for(shows)
            .control(button, "quick-does".into(), radius::BUTTON, cx)
            .into_any_element()
    }
    #[cfg_attr(target_os = "ios", allow(unused_variables))]
    pub(super) fn rows_shown(
        &self,
        rows: &Rows,
        shows: bool,
        page: &super::Page,
        style: &Style,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scale = if shows { self.zoom.now().scale } else { 1. };
        let tall = self.row_height(scale);
        let width = (self.room.width - 2. * MARGIN).min(WIDEST * scale);
        let left = ((self.room.width - width) / 2.).round();
        let find = self.find.as_ref().filter(|_| shows);
        let near = self.near(&page.scroll, tall, rows.rows.len());
        let mut shown: Vec<AnyElement> = near
            .map(|at| {
                let row = &rows.rows[at];
                let name = StyledText::new(row.name.clone());
                let name = match find {
                    Some(find) => name.with_highlights(find.lit(at, style.accent)),
                    None => name,
                };
                let inset = (row.depth.min(8) as f32) * IN * scale;
                div()
                    .absolute()
                    .left(px(left))
                    .w(px(width))
                    .top(px(HEADER + at as f32 * tall))
                    .h(px(tall))
                    .pl(px(inset))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(14. * scale))
                    .border_b_1()
                    .border_color(white().opacity(0.07))
                    .child(icon(row.icon, (16. * scale).round()))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .children(row.size.clone().map(|size| {
                        div()
                            .flex_none()
                            .text_size(px(13. * scale))
                            .text_color(style.muted)
                            .child(size)
                    }))
                    .into_any_element()
            })
            .collect();
        let count = rows.rows.len();
        if rows.more {
            shown.push(self.cut(count, tall, left, style));
        }
        #[cfg(target_os = "ios")]
        let does: Option<AnyElement> = None;
        #[cfg(not(target_os = "ios"))]
        let does = {
            let entry = &page.item.entry;
            let trashed = self
                .browser
                .upgrade()
                .is_some_and(|browser| browser.read(cx).viewing_trash());
            let does = match entry.directory {
                true => Some(("Open folder", Cmd::QuickOpen(entry.clone()))),
                false => {
                    let extract = Cmd::Extract(page.item.path.clone(), entry.inode);
                    (!trashed && !entry.link).then_some(("Extract", extract))
                }
            };

            does.map(|(label, cmd)| self.does(label, cmd, shows, cx))
        };

        let height = (count + usize::from(rows.more)) as f32 * tall;
        self.scrolled(&page.scroll, height, shown, does, style)
    }
    /// The line that says there's more than is shown.
    fn cut(&self, count: usize, tall: f32, left: f32, style: &Style) -> AnyElement {
        div()
            .absolute()
            .left(px(left))
            .top(px(HEADER + count as f32 * tall))
            .h(px(tall))
            .flex()
            .items_center()
            .text_size(px(13.))
            .text_color(style.muted)
            .child(format!("Only the first {count} rows are shown"))
            .into_any_element()
    }
    pub(super) fn table_shown(
        &self,
        table: &Table,
        shows: bool,
        page: &super::Page,
        style: &Style,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scale = if shows { self.zoom.now().scale } else { 1. };
        let tall = self.row_height(scale);
        let (sheet, widths) = (table.sheet(), &table.widths[table.at]);
        let over = table.over(self.room, scale);
        let width = table.width() * scale;
        let left = match over > 0. {
            true => MARGIN - table.across.min(over),
            false => ((self.room.width - width) / 2.).round(),
        };
        let find = self.find.as_ref().filter(|_| shows);
        let headed = table.headed();
        let near = self.near(&page.scroll, tall, sheet.rows.len());
        let mut shown: Vec<AnyElement> = near
            .map(|at| {
                let marks: Vec<_> = find
                    .into_iter()
                    .flat_map(|find| find.lit(at, style.accent))
                    .collect();
                let heads = headed && at == 0;
                let (mut from, mut begins) = (0., 0);
                let cells = widths.iter().enumerate().filter_map(|(column, width)| {
                    let words = sheet.rows[at].get(column);
                    let begun = begins;
                    begins += words.map_or(0, String::len) + 1;
                    let place = (from * scale, width * scale);
                    from += width;
                    // Only those in sight.
                    let seen = left + place.0 < self.room.width && left + place.0 + place.1 > 0.;
                    let words = words.filter(|words| seen && !words.is_empty())?;
                    let within = begun..begun + words.len();
                    let marks = marks.iter().filter_map(|(mark, lit)| {
                        let from = mark.start.max(within.start);
                        let until = mark.end.min(within.end);
                        (from < until).then(|| (from - begun..until - begun, *lit))
                    });
                    // A heading's over its numbers, which end their column.
                    let mut under = sheet.rows[1..].iter().take(8);
                    let number = match heads {
                        true => under
                            .find_map(|row| row.get(column).filter(|cell| !cell.is_empty()))
                            .is_some_and(|cell| is_number(cell)),
                        false => is_number(words),
                    };
                    // On one line, whatever it's in the cell.
                    let line = words.replace(['\n', '\r', '\t'], " ");
                    let line = StyledText::new(line).with_highlights(marks);
                    Some(
                        div()
                            .absolute()
                            .left(px(place.0))
                            .w(px(place.1))
                            .h_full()
                            .px(px(PAD))
                            .flex()
                            .items_center()
                            .when(number, |cell| cell.justify_end())
                            .child(div().min_w_0().truncate().child(line)),
                    )
                });
                let cells: Vec<_> = cells.collect();
                div()
                    .absolute()
                    .left(px(left))
                    .w(px(width))
                    .top(px(HEADER + at as f32 * tall))
                    .h(px(tall))
                    .text_size(px(13. * scale))
                    .border_b_1()
                    .border_color(white().opacity(if heads { 0.2 } else { 0.07 }))
                    .when(heads, |row| row.font_weight(FontWeight::SEMIBOLD))
                    .children(cells)
                    .into_any_element()
            })
            .collect();
        let count = sheet.rows.len();
        if sheet.cut {
            shown.push(self.cut(count, tall, MARGIN + PAD, style));
        }
        let height = (count + usize::from(sheet.cut)) as f32 * tall;
        let sheets = (table.sheets.len() > 1).then(|| self.sheets(table, shows, cx));
        self.scrolled(&page.scroll, height, shown, sheets, style)
    }
    /// The names of its sheets, to go from one to another.
    fn sheets(&self, table: &Table, shows: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut style = dark(cx);
        style.accent = skaera::rgb(BLUE).into();
        let group = table.sheets.iter().enumerate();
        let group = group.fold(
            ToggleGroup::new("quick-sheets").round(),
            |group, (at, sheet)| {
                let name = line(&sheet.name);
                group.toggle(Toggle::new(format!("quick-sheet-{at}"), name))
            },
        );
        let ring = self.ring_for(shows);
        let group = group
            .label("Sheets")
            .active(table.at)
            .on_activate(cx.listener(|view, at: &usize, w, cx| {
                if let Content::Table(table) = &mut view.page.content {
                    (table.at, table.across) = (*at, 0.);
                    let top = skaera::point(px(0.), px(0.));
                    view.page.scroll.handle.set_offset(top);
                    view.find_again(cx);
                }
                view.wake(w, cx);
                cx.notify();
            }))
            .build_with(&style, |at, toggle| {
                let id = format!("quick-sheet-{at}");
                let named = id.clone();
                let toggle = toggle.debug_selector(move || named.clone());
                ring.toggle(toggle, SharedString::from(id).into(), cx)
            });
        div()
            .id("quick-sheets-room")
            .max_w(px(self.room.width - 2. * MARGIN))
            .overflow_x_scroll()
            // Solid enough to read over the rows.
            .child(super::glass::seen(20., 1.).p(px(2.)).child(group))
            .into_any_element()
    }
    /// The wheel or fingers go along a table that's wider than the window.
    /// Whether they did.
    pub(super) fn along_table(
        &mut self,
        event: &skaera::ScrollWheelEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let (room, scale) = (self.room, self.zoom.now().scale);
        let Content::Table(table) = &mut self.page.content else {
            return false;
        };
        if event.touch_phase != skaera::TouchPhase::Moved {
            // Whoever had its start hears its end too.
            table.along = false;
            return false;
        }
        let by = event.delta.pixel_delta(px(20.)).map(f32::from);
        // With Shift, a wheel that only goes up and down goes along.
        let by = if event.modifiers.shift && by.x == 0. {
            by.y
        } else {
            by.x
        };
        let up = f32::from(event.delta.pixel_delta(px(20.)).y);
        let over = table.over(room, scale);
        let to = (table.across - by).clamp(0., over);
        let goes = to != table.across && (event.modifiers.shift || by.abs() > up.abs());
        if !goes && !table.along {
            return false;
        }
        // A wheel has no fingers to lift.
        table.along = matches!(event.delta, skaera::ScrollDelta::Pixels(_));
        table.across = to;
        cx.notify();
        true
    }
    /// Shift with an arrow key goes along one. Whether a table shows.
    pub(super) fn step_table(&mut self, on: bool, cx: &mut Context<Self>) -> bool {
        let (room, scale) = (self.room, self.zoom.now().scale);
        let Content::Table(table) = &mut self.page.content else {
            return false;
        };
        let by = room.width * if on { 0.5 } else { -0.5 };
        table.across = (table.across + by).clamp(0., table.over(room, scale));
        cx.notify();
        true
    }
    #[cfg(test)]
    pub(crate) fn table_across(&self) -> f32 {
        match &self.page.content {
            Content::Table(table) => table.across,
            _ => 0.,
        }
    }
    /// Brings a cell into view, by where its row is found.
    pub(super) fn reveal_cell(&mut self, row: usize, found: usize) {
        let (room, scale) = (self.room, self.zoom.now().scale);
        let Content::Table(table) = &mut self.page.content else {
            return;
        };
        let (mut begins, mut left) = (0, 0.);
        let cells = &table.sheets[table.at].rows[row];
        for (words, width) in cells.iter().zip(&table.widths[table.at]) {
            if found <= begins + words.len() {
                let (from, until) = (left * scale, (left + width) * scale);
                let seen = room.width - 2. * MARGIN;
                table.across = table.across.min(from).max(until - seen);
                break;
            }
            begins += words.len() + 1;
            left += width;
        }
        table.across = table.across.clamp(0., table.over(room, scale));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_headed_by_words_and_as_wide_as_what_is_in_it() {
        let sheet = |text| Table::new(vec![sheets::values(text)]);
        let table = sheet("Name,Many\nA boat with quite a long name,12\n");
        assert!(table.headed());
        assert!(table.widths[0][0] > table.widths[0][1]);
        assert!(!sheet("1,2\n3,4\n").headed());
        assert!(!sheet("Name,Many\n").headed());
        assert!(is_number("-1,200.5") && is_number("7%") && !is_number("12 boats"));
    }
}
