/// The most rows and columns of a sheet, and letters of a cell.
pub const ROWS: usize = 20_000;
pub(crate) const COLUMNS: usize = 256;
pub(crate) const LETTERS: usize = 1000;
/// The most sheets, and cells and letters of them all.

pub(crate) const CELLS: usize = 1_000_000;
const ALL: usize = 32 << 20;

/// How many more cells and letters there's room for.
pub(crate) struct Left {
    cells: usize,
    letters: usize,
}
impl Left {
    pub(crate) const ALL: Self = Left {
        cells: CELLS,
        letters: ALL,
    };
    pub(crate) fn none(&self) -> bool {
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
    pub(crate) fn put(&mut self, row: usize, column: usize, mut words: String, left: &mut Left) {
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
