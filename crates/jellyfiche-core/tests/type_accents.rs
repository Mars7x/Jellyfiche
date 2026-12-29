//! The colours of file types are those of `data/file_type_colours.csv`. After a change to
//! it, write them into the code with:
//!
//! ```sh
//! UPDATE_ACCENTS=1 cargo test -p jellyfiche-core --test type_accents
//! ```

use std::{collections::BTreeMap, fs};

const CODE: &str = "src/type_accents.rs";
const START: &str = "pub const ACCENTS: &[(&str, u32)] = &[\n";
const END: &str = "];\n";

/// Endings that take another's colour.
const SAME: &[(&str, &str)] = &[
    ("TIF", "TIFF"),
    ("MID", "MIDI"),
    ("HTM", "HTML"),
    ("YML", "YAML"),
    ("CXX", "CPP"),
    ("CC", "CPP"),
    ("HPP", "H"),
    ("WOFF", "WOFF2"),
    ("FLATPAKREF", "FLATPAK"),
    ("FLATPAKREPO", "FLATPAK"),
    ("M4V", "MP4"),
    ("OPUS", "OGG"),
    ("SQLITE3", "SQLITE"),
];

/// The fields of a row, each in quotation marks.
fn fields(row: &str) -> Vec<&str> {
    row.trim_matches('"').split("\",\"").collect()
}

/// The table's lines, as the CSV has the colours.
fn table(csv: &str) -> String {
    let mut colours = BTreeMap::new();
    for row in csv.lines().skip(1) {
        let row = fields(row);
        let (names, hex) = (row[0], row[2]);
        // Those that need a look inside the file aren't guessed from its name.
        if ["(identified", "(confirmed", "(application bundle)"]
            .iter()
            .any(|kind| names.contains(kind))
        {
            continue;
        }
        let colour = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap();
        for ending in names
            .split(" (")
            .next()
            .unwrap()
            .to_uppercase()
            .split(" / ")
        {
            let again = colours.insert(ending.to_owned(), colour);
            assert_eq!(again, None, "{ending} is in the CSV twice");
        }
    }
    for (ending, other) in SAME {
        colours.insert((*ending).to_owned(), colours[*other]);
    }
    colours
        .iter()
        .map(|(ending, colour)| format!("    (\"{ending}\", 0x{colour:06x}),\n"))
        .collect()
}

#[test]
fn the_colours_are_the_csvs() {
    let expected = table(&fs::read_to_string("../../data/file_type_colours.csv").unwrap());
    let code = fs::read_to_string(CODE).unwrap();
    let (before, rest) = code.split_once(START).unwrap();
    let (table, after) = rest.split_once(END).unwrap();
    if std::env::var_os("UPDATE_ACCENTS").is_some() {
        fs::write(CODE, [before, START, &expected, END, after].concat()).unwrap();
        return;
    }
    assert!(
        table == expected,
        "{CODE} isn't as data/file_type_colours.csv says: run this test with UPDATE_ACCENTS=1"
    );
}
