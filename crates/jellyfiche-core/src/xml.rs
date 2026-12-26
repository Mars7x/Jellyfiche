//! XML read a bit at a time, however long it is.
use quick_xml::{Reader, escape::resolve_predefined_entity, events::Event};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read},
    ops::ControlFlow,
    path::Path,
};

pub(crate) enum Bit<'a> {
    /// What it's called, without where the name is from, and what it's given.
    Open(&'a str, &'a [(String, String)]),
    Close(&'a str),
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
    let mut buffer = Vec::new();
    let named = |name: &[u8]| String::from_utf8_lossy(name).into_owned();
    loop {
        buffer.clear();
        let event = reader.read_event_into(&mut buffer);
        let goes_on = match event.map_err(io::Error::other)? {
            Event::Start(tag) => {
                let given = tag.attributes().filter_map(Result::ok).map(|given| {
                    let value = String::from_utf8_lossy(&given.value);
                    let value = quick_xml::escape::unescape(&value)
                        .map_or_else(|_| value.to_string(), |value| value.into_owned());
                    (named(given.key.local_name().as_ref()), value)
                });
                let given: Vec<_> = given.collect();
                each(Bit::Open(&named(tag.local_name().as_ref()), &given))
            }
            Event::End(tag) => each(Bit::Close(&named(tag.local_name().as_ref()))),
            Event::Text(text) => each(Bit::Text(&String::from_utf8_lossy(&text))),
            Event::CData(text) => each(Bit::Text(&String::from_utf8_lossy(&text))),
            Event::GeneralRef(sign) => match sign.resolve_char_ref() {
                Ok(Some(letter)) => each(Bit::Text(letter.encode_utf8(&mut [0; 4]))),
                _ => match resolve_predefined_entity(&String::from_utf8_lossy(&sign)) {
                    Some(sign) => each(Bit::Text(sign)),
                    None => ControlFlow::Continue(()),
                },
            },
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
pub(crate) struct Parts(zip::ZipArchive<BufReader<File>>);
impl Parts {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let mut file = BufReader::new(File::open(path)?);
        crate::extract::zip_budget(&mut file)?;
        let parts = zip::ZipArchive::new(file).map_err(io::Error::other)?;
        Ok(Parts(parts))
    }
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.0.file_names()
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
