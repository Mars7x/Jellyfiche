//! What's in a spreadsheet, as it's read: Excel, OpenDocument, and values
//! with commas or tabs between.
use crate::{
    reading::Source,
    xml::{Bit, Parts, given},
};
use std::{collections::HashMap, io, ops::ControlFlow};

/// The most rows and columns of a sheet, and letters of a cell.
pub const ROWS: usize = 20_000;
const COLUMNS: usize = 256;
const LETTERS: usize = 1000;
/// The most sheets, and cells and letters of them all.
const SHEETS: usize = 256;
const CELLS: usize = 1_000_000;
const ALL: usize = 32 << 20;

/// How many more cells and letters there's room for.
struct Left {
    cells: usize,
    letters: usize,
}
impl Left {
    const ALL: Self = Left {
        cells: CELLS,
        letters: ALL,
    };
    fn none(&self) -> bool {
        self.cells == 0 || self.letters == 0
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    /// There's more of it.
    pub cut: bool,
}
impl Sheet {
    fn put(&mut self, row: usize, column: usize, mut words: String, left: &mut Left) {
        if words.is_empty() {
            return;
        }
        if row >= ROWS || column >= COLUMNS || left.none() {
            self.cut = true;
            return;
        }
        if words.len() > LETTERS {
            words.truncate(words.floor_char_boundary(LETTERS));
        }
        if self.rows.len() <= row {
            self.rows.resize(row + 1, vec![]);
        }
        let cells = &mut self.rows[row];
        // Empty ones on the way to it take room too.
        let more = (column + 1).saturating_sub(cells.len());
        if more > 0 {
            cells.resize(column + 1, String::new());
        }
        left.cells = left.cells.saturating_sub(more);
        left.letters = left.letters.saturating_sub(words.len());
        cells[column] = words;
    }
}

/// Whether [`read`] reads a file of this type.
pub fn reads(key: &str) -> bool {
    matches!(key, "XLSX" | "XLSM" | "ODS")
}
pub(crate) fn read(input: Box<dyn Source>) -> io::Result<Vec<Sheet>> {
    let mut parts = Parts::open(input)?;
    let excel = parts.names().any(|name| name == "xl/workbook.xml");
    let sheets = match excel {
        true => excel_sheets(&mut parts)?,
        false => open_sheets(&mut parts)?,
    };
    match sheets.is_empty() {
        true => Err(io::ErrorKind::InvalidData.into()),
        false => Ok(sheets),
    }
}

/// Values with something between, quoted or not.
pub fn values(text: &str) -> Sheet {
    let (mut sheet, mut left) = (Sheet::default(), Left::ALL);
    // What there's most of in the first line is what's between them.
    let first = text.lines().next().unwrap_or_default();
    let between = [',', '\t', ';', '|'].into_iter().rev();
    let between = between.max_by_key(|mark| first.matches(*mark).count());
    let between = between.unwrap_or(',');
    let (mut row, mut column, mut cell, mut quoted) = (0, 0, String::new(), false);
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            _ if quoted => cell.push(letter),
            '\r' if letters.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                sheet.put(row, column, std::mem::take(&mut cell), &mut left);
                (row, column) = (row + 1, 0);
                if row > ROWS {
                    break;
                }
            }
            _ if letter == between => {
                sheet.put(row, column, std::mem::take(&mut cell), &mut left);
                column += 1;
            }
            _ => cell.push(letter),
        }
    }
    sheet.put(row, column, cell, &mut left);
    sheet
}

/// How a number's to be written.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Plain,
    Percent,
    Date,
    Time,
}
fn style(id: u32, codes: &HashMap<u32, String>) -> Style {
    match id {
        9 | 10 => Style::Percent,
        14..=17 | 22 | 27..=31 | 36 | 50..=58 => Style::Date,
        18..=21 | 45..=47 => Style::Time,
        _ => {
            // Not what's quoted, nor the name of a colour or a currency.
            let (mut plain, mut quoted, mut named) = (String::new(), false, false);
            for letter in codes.get(&id).map_or("", |code| code).chars() {
                match letter {
                    '"' => quoted = !quoted,
                    '[' => named = true,
                    ']' => named = false,
                    _ if quoted || named => {}
                    _ => plain.push(letter.to_ascii_lowercase()),
                }
            }
            if plain.contains('%') {
                Style::Percent
            } else if plain.contains('y') || plain.contains('d') {
                Style::Date
            } else if plain.contains('h') || plain.contains("s") {
                Style::Time
            } else {
                Style::Plain
            }
        }
    }
}
fn number(words: &str, style: Style, from_1904: bool) -> String {
    let Ok(value) = words.trim().parse::<f64>() else {
        return words.to_owned();
    };
    let plain = |value: f64| {
        // As many figures as are sure.
        let value: f64 = format!("{value:.14e}").parse().unwrap_or(value);
        value.to_string()
    };
    let time = |day: f64| {
        let minutes = (day.fract() * 1440.).round() as u32 % 1440;
        format!("{}:{:02}", minutes / 60, minutes % 60)
    };
    match style {
        Style::Percent => format!("{}%", plain(value * 100.)),
        Style::Time if (0. ..1.).contains(&value) => time(value),
        Style::Date if (1. ..2_958_466.).contains(&value) => {
            let day = value as i64 + if from_1904 { 1462 } else { 0 };
            // Excel has a February 29 in 1900.
            let day = if day < 60 { day + 1 } else { day };
            let first = time::Date::from_calendar_date(1899, time::Month::December, 30);
            let date = first
                .ok()
                .and_then(|first| first.checked_add(time::Duration::days(day)));
            let Some(date) = date else {
                return plain(value);
            };
            let said = format!("{} {}, {}", date.month(), date.day(), date.year());
            match value.fract() > 0. {
                true => format!("{said}, {}", time(value)),
                false => said,
            }
        }
        _ => plain(value),
    }
}
/// The row and column "BC12" is, from none.
fn place(name: &str) -> Option<(usize, usize)> {
    let letters = name.bytes().take_while(u8::is_ascii_alphabetic).count();
    let column = name[..letters].bytes().try_fold(0usize, |column, letter| {
        let letter = usize::from(letter.to_ascii_uppercase() - b'A') + 1;
        column.checked_mul(26)?.checked_add(letter)
    })?;
    let row: usize = name[letters..].parse().ok()?;
    Some((row.checked_sub(1)?, column.checked_sub(1)?))
}

fn excel_sheets(parts: &mut Parts) -> io::Result<Vec<Sheet>> {
    let goes_on = ControlFlow::Continue(());
    let (mut named, mut from_1904) = (vec![], false);
    parts.walk("xl/workbook.xml", |bit| {
        match bit {
            Bit::Open("sheet", all)
                if given(all, "state").is_none_or(|state| state == "visible") =>
            {
                let of = |name| given(all, name).unwrap_or_default().to_owned();
                named.push((of("name"), of("id")));
            }
            Bit::Open("workbookPr", all) => {
                from_1904 = matches!(given(all, "date1904"), Some("1" | "true"));
            }
            _ => {}
        }
        goes_on
    })?;
    let mut leads = HashMap::new();
    parts.walk("xl/_rels/workbook.xml.rels", |bit| {
        if let Bit::Open("Relationship", all) = bit
            && let (Some(id), Some(to)) = (given(all, "Id"), given(all, "Target"))
        {
            let to = match to.strip_prefix('/') {
                Some(whole) => whole.to_owned(),
                None => format!("xl/{to}"),
            };
            leads.insert(id.to_owned(), to);
        }
        goes_on
    })?;
    // Words are kept apart from where they are, each once.
    let (mut shared, mut lettered, mut sounds) = (vec![], false, false);
    if parts.names().any(|name| name == "xl/sharedStrings.xml") {
        parts.walk("xl/sharedStrings.xml", |bit| {
            match bit {
                Bit::Open("si", _) if shared.len() >= CELLS => return ControlFlow::Break(()),
                Bit::Open("si", _) => shared.push(String::new()),
                Bit::Open("rPh", _) => sounds = true,
                Bit::Close("rPh") => sounds = false,
                Bit::Open("t", _) => lettered = !sounds,
                Bit::Close("t") => lettered = false,
                Bit::Text(words) if lettered => {
                    if let Some(last) = shared.last_mut().filter(|last| last.len() < LETTERS) {
                        last.push_str(words);
                    }
                }
                _ => {}
            }
            goes_on
        })?;
    }
    let (mut codes, mut styles, mut in_cells) = (HashMap::new(), vec![], false);
    if parts.names().any(|name| name == "xl/styles.xml") {
        parts.walk("xl/styles.xml", |bit| {
            let id = |all: &[(String, String)]| given(all, "numFmtId")?.parse::<u32>().ok();
            match bit {
                Bit::Open("numFmt", all) => {
                    if let (Some(id), Some(code)) = (id(all), given(all, "formatCode")) {
                        codes.insert(id, code.to_owned());
                    }
                }
                Bit::Open("cellXfs", _) => in_cells = true,
                Bit::Close("cellXfs") => in_cells = false,
                Bit::Open("xf", all) if in_cells => {
                    styles.push(style(id(all).unwrap_or(0), &codes));
                }
                _ => {}
            }
            goes_on
        })?;
    }
    let (mut sheets, mut left) = (vec![], Left::ALL);
    for (name, id) in named.into_iter().take(SHEETS) {
        // A chart by itself has no cells.
        let Some(part) = leads.get(&id).filter(|part| part.contains("worksheets")) else {
            continue;
        };
        let mut sheet = Sheet {
            name,
            ..Default::default()
        };
        let (mut at, mut kind, mut as_style) = ((0, 0), String::new(), Style::Plain);
        let (mut words, mut reads) = (String::new(), false);
        parts.walk(part, |bit| {
            match bit {
                Bit::Open("row", all) => {
                    let row = given(all, "r").and_then(|row| row.parse::<usize>().ok());
                    at = (row.map_or(at.0, |row| row.saturating_sub(1)), 0);
                    if at.0 >= ROWS || left.none() {
                        sheet.cut = true;
                        return ControlFlow::Break(());
                    }
                }
                Bit::Close("row") => at.0 += 1,
                Bit::Open("c", all) => {
                    at = given(all, "r").and_then(place).unwrap_or(at);
                    kind = given(all, "t").unwrap_or("n").to_owned();
                    let by = given(all, "s").and_then(|at| at.parse::<usize>().ok());
                    let by = by.and_then(|at| styles.get(at).copied());
                    as_style = by.unwrap_or(Style::Plain);
                    words.clear();
                }
                Bit::Open("v" | "t", _) => reads = true,
                Bit::Close("v" | "t") => reads = false,
                Bit::Text(more) if reads => words.push_str(more),
                Bit::Close("c") => {
                    let said = match &*kind {
                        "s" => {
                            let at = words.trim().parse::<usize>().ok();
                            at.and_then(|at| shared.get(at).cloned())
                                .unwrap_or_default()
                        }
                        "b" => if words.trim() == "1" { "TRUE" } else { "FALSE" }.to_owned(),
                        "n" => number(&words, as_style, from_1904),
                        _ => std::mem::take(&mut words),
                    };
                    sheet.put(at.0, at.1, said, &mut left);
                    at.1 += 1;
                }
                _ => {}
            }
            goes_on
        })?;
        sheets.push(sheet);
    }
    Ok(sheets)
}

fn open_sheets(parts: &mut Parts) -> io::Result<Vec<Sheet>> {
    let (mut sheets, mut left) = (Vec::<Sheet>::new(), Left::ALL);
    let (mut at, mut rows, mut columns) = ((0, 0), 1, 1);
    let (mut words, mut within, mut noted) = (String::new(), false, false);
    parts.walk("content.xml", |bit| {
        let many = |all, name| -> usize {
            let many = given(all, name).and_then(|many| many.parse().ok());
            many.unwrap_or(1)
        };
        match bit {
            Bit::Open("annotation", _) => noted = true,
            Bit::Close("annotation") => noted = false,
            _ if noted => {}
            Bit::Open("table", all) => {
                let name = given(all, "name").unwrap_or_default().to_owned();
                sheets.push(Sheet {
                    name,
                    ..Default::default()
                });
                at = (0, 0);
            }
            Bit::Open("table-row", all) => {
                at.1 = 0;
                rows = many(all, "number-rows-repeated");
            }
            Bit::Close("table-row") => {
                // The same again, as many times as it says; empty ones only
                // take their place.
                if let Some(sheet) = sheets.last_mut()
                    && let Some(row) = sheet.rows.get(at.0).cloned()
                {
                    for again in 1..rows.min(ROWS) {
                        for (column, words) in row.iter().enumerate() {
                            sheet.put(at.0 + again, column, words.clone(), &mut left);
                        }
                    }
                }
                at.0 = at.0.saturating_add(rows);
            }
            Bit::Open("table-cell" | "covered-table-cell", all) => {
                columns = many(all, "number-columns-repeated");
                words.clear();
            }
            Bit::Open("p", _) => {
                if !words.is_empty() {
                    words.push(' ');
                }
                within = true;
            }
            Bit::Close("p") => within = false,
            Bit::Open("s", all) if within => {
                words.extend(std::iter::repeat_n(' ', many(all, "c").min(200)));
            }
            Bit::Text(more) if within && words.len() < LETTERS => words.push_str(more),
            Bit::Close("table-cell" | "covered-table-cell") => {
                if let Some(sheet) = sheets.last_mut().filter(|_| !words.is_empty()) {
                    for again in 0..columns.min(COLUMNS) {
                        sheet.put(at.0, at.1 + again, words.clone(), &mut left);
                    }
                }
                at.1 = at.1.saturating_add(columns);
            }
            _ => {}
        }
        match left.none() || sheets.len() > SHEETS {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        }
    })?;
    Ok(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn made(parts: &[(&str, &str)]) -> io::Result<Vec<Sheet>> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, words) in parts {
            let plain = zip::write::SimpleFileOptions::default();
            zip.start_file(*name, plain).unwrap();
            zip.write_all(words.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        read(Box::new(std::fs::File::open(&path)?))
    }
    #[test]
    fn values_are_told_apart_whatever_is_between_and_however_quoted() {
        let sheet = values("name;note\r\n\"a;b\";\"say \"\"hi\"\"\"\nlast;\"two\nlines\"");
        assert_eq!(sheet.rows[0], ["name", "note"]);
        assert_eq!(sheet.rows[1], ["a;b", "say \"hi\""]);
        assert_eq!(sheet.rows[2], ["last", "two\nlines"]);
        assert_eq!(
            values("a,b\n,\n1,2").rows,
            [vec!["a", "b"], vec![], vec!["1", "2"]]
        );
        assert!(values(&"1\n".repeat(ROWS + 5)).cut);
    }
    #[test]
    fn an_excel_book_is_read_with_its_dates_and_shares() {
        let sheets = made(&[
            (
                "xl/workbook.xml",
                "<w xmlns:r=\"r\"><sheets><sheet name=\"Spring\" r:id=\"a\"/><sheet name=\"Old\" state=\"hidden\" r:id=\"a\"/></sheets></w>",
            ),
            (
                "xl/_rels/workbook.xml.rels",
                "<R><Relationship Id=\"a\" Target=\"worksheets/sheet1.xml\"/></R>",
            ),
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>Berth</t></si><si><r><t>Sea </t></r><r><t>&amp; sun</t></r></si></sst>",
            ),
            (
                "xl/styles.xml",
                "<s><numFmts><numFmt numFmtId=\"164\" formatCode=\"[Red]yyyy\"/></numFmts><cellStyleXfs><xf numFmtId=\"9\"/></cellStyleXfs>\
                 <cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"164\"/><xf numFmtId=\"9\"/></cellXfs></s>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                "<w><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"C1\" t=\"s\"><v>1</v></c></row>\
                 <row r=\"3\"><c r=\"A3\" s=\"1\"><f>1+1</f><v>46381</v></c><c r=\"B3\" s=\"2\"><v>0.07</v></c><c><v>0.30000000000000004</v></c></row></sheetData></w>",
            ),
        ])
        .unwrap();
        assert_eq!(sheets.len(), 1);
        assert_eq!((&*sheets[0].name, sheets[0].cut), ("Spring", false));
        assert_eq!(sheets[0].rows[0], ["Berth", "", "Sea & sun"]);
        assert!(sheets[0].rows[1].is_empty());
        assert_eq!(sheets[0].rows[2], ["December 25, 2026", "7%", "0.3"]);
    }
    #[test]
    fn an_open_one_repeats_what_it_says_but_not_a_million_empty_rows() {
        let sheets = made(&[(
            "content.xml",
            "<o xmlns:table=\"t\" xmlns:text=\"x\"><table:table table:name=\"A\">\
             <table:table-row><table:table-cell table:number-columns-repeated=\"2\"><text:p>x</text:p></table:table-cell></table:table-row>\
             <table:table-row table:number-rows-repeated=\"1048570\"><table:table-cell table:number-columns-repeated=\"16384\"/></table:table-row>\
             </table:table></o>",
        )])
        .unwrap();
        assert_eq!(sheets[0].rows, [["x", "x"]]);
        assert!(!sheets[0].cut);
    }
    #[test]
    fn cells_are_found_by_name() {
        assert_eq!(place("A1"), Some((0, 0)));
        assert_eq!(place("BC12"), Some((11, 54)));
        assert_eq!(place("12"), None);
        assert_eq!(place("ZZZZZZZZZZZZZZZZZZZZ1"), None);
    }
}
