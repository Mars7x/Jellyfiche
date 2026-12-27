//! What a document says, as plain text: Word, OpenDocument and slides.
use crate::{
    reading::Source,
    xml::{Bit, Parts, given},
};
use std::{io, ops::ControlFlow};

/// The most text that's kept.
const MOST: usize = 16 << 20;

/// Whether [`read`] reads a file of this type.
pub fn reads(key: &str) -> bool {
    matches!(key, "DOCX" | "ODT" | "PPTX" | "ODP")
}
/// Its text, and whether there's more.
pub(crate) fn read(input: Box<dyn Source>) -> io::Result<(String, bool)> {
    let mut parts = Parts::open(input)?;
    let mut slides: Vec<(usize, String)> = parts
        .names()
        .filter_map(|name| {
            let number = name
                .strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?;
            Some((number.parse().ok()?, name.clone().into_owned()))
        })
        .collect();
    slides.sort();
    let mut text = Text::default();
    if !slides.is_empty() {
        for (_, name) in slides {
            parts.walk(&name, |bit| text.take(bit))?;
            text.apart();
        }
    } else {
        let word = parts.names().any(|name| name == "word/document.xml");
        let name = if word {
            "word/document.xml"
        } else {
            "content.xml"
        };
        parts.walk(name, |bit| text.take(bit))?;
    }
    let cut = text.words.len() >= MOST;
    Ok((text.words.trim_end().to_owned(), cut))
}

#[derive(Default)]
struct Text {
    words: String,
    /// How many paragraphs it's in, one in another, and how much of the text
    /// is its own.
    within: usize,
    /// It's in what isn't said: a note in the margin, or something written
    /// again for older apps.
    left_out: usize,
    /// It's in letters, rather than what's between the marks round them.
    lettered: bool,
}
impl Text {
    fn apart(&mut self) {
        if !self.words.is_empty() && !self.words.ends_with("\n\n") {
            self.words.push('\n');
        }
    }
    fn take(&mut self, bit: Bit) -> ControlFlow<()> {
        const LEFT_OUT: [&str; 4] = ["Fallback", "annotation", "tracked-changes", "forms"];
        match bit {
            Bit::Open(name, _) if self.left_out > 0 || LEFT_OUT.contains(&name) => {
                self.left_out += 1;
            }
            Bit::Close(_) if self.left_out > 0 => self.left_out -= 1,
            Bit::Text(_) if self.left_out > 0 => {}
            Bit::Open("p" | "h", _) => self.within += 1,
            Bit::Close("p" | "h") => {
                self.within = self.within.saturating_sub(1);
                self.words.push('\n');
                self.apart();
            }
            Bit::Open("t", _) => self.lettered = true,
            Bit::Close("t") => self.lettered = false,
            // One of Word's is among what it says of its places for tabs too.
            Bit::Open("tab", []) => self.words.push('\t'),
            Bit::Open("br" | "line-break", _) => self.words.push('\n'),
            Bit::Open("s", given_) if self.within > 0 => {
                let many = given(given_, "c").and_then(|many| many.parse().ok());
                self.words
                    .extend(std::iter::repeat_n(' ', many.unwrap_or(1).min(200)));
            }
            Bit::Text(words) if self.within > 0 => {
                // Between the marks of Word's own there's only room.
                if self.lettered || !words.trim().is_empty() || !words.contains('\n') {
                    self.words.push_str(words);
                }
            }
            _ => {}
        }
        match self.words.len() < MOST {
            true => ControlFlow::Continue(()),
            false => ControlFlow::Break(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, path::Path};

    fn read(path: &Path) -> io::Result<(String, bool)> {
        super::read(Box::new(std::fs::File::open(path)?))
    }

    fn made(name: &str, parts: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, words) in parts {
            let plain = zip::write::SimpleFileOptions::default();
            zip.start_file(*name, plain).unwrap();
            zip.write_all(words.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        (folder, path)
    }
    #[test]
    fn a_word_document_says_its_paragraphs() {
        let (_folder, path) = made(
            "a.docx",
            &[(
                "word/document.xml",
                "<w:document xmlns:w=\"w\"><w:body><w:p><w:pPr><w:tabs><w:tab w:pos=\"9\"/></w:tabs></w:pPr>\
                 <w:r><w:t>Salt &amp; </w:t></w:r>\n<w:r><w:t xml:space=\"preserve\">sea</w:t><w:tab/>\
                 <w:instrText>PAGE</w:instrText></w:r></w:p><w:p><w:r><w:t>Two&#233;</w:t></w:r></w:p>\
                 </w:body></w:document>",
            )],
        );
        let (words, cut) = read(&path).unwrap();
        assert_eq!((&*words, cut), ("Salt & sea\tPAGE\n\nTwoé", false));
    }
    #[test]
    fn an_open_document_and_slides_are_read_too() {
        let (_folder, path) = made(
            "a.odt",
            &[(
                "content.xml",
                "<o:d xmlns:o=\"o\" xmlns:text=\"t\"><text:h>One</text:h><text:p>a<text:s text:c=\"3\"/>b\
                 <o:annotation><text:p>no</text:p></o:annotation><text:span>c</text:span></text:p></o:d>",
            )],
        );
        assert_eq!(read(&path).unwrap().0, "One\n\na   bc");
        let slide = |words: &str| format!("<s xmlns:a=\"a\"><a:p><a:t>{words}</a:t></a:p></s>");
        let (two, ten) = (slide("Two"), slide("Ten"));
        let parts = [
            ("ppt/slides/slide10.xml", &*ten),
            ("ppt/slides/slide2.xml", &*two),
        ];
        let (_folder, path) = made("a.pptx", &parts);
        assert_eq!(read(&path).unwrap().0, "Two\n\nTen");
    }
    #[test]
    fn what_is_no_document_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.docx");
        std::fs::write(&path, b"no").unwrap();
        assert!(read(&path).is_err());
    }
}
