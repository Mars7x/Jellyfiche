//! iOS cannot launch the Linux helper. Read a bounded, coordinated snapshot
//! on the background executor using the same renderer and text/link readers.
pub use crate::pdf_render::Closed;
use crate::{
    pdf_links::{Finder, Link},
    pdf_render::{render, sane},
    pdf_text::{self, Words},
};
use hayro::{
    RenderCache,
    hayro_interpret::{InterpreterCache, InterpreterSettings},
    hayro_syntax::{self, DecryptionError, LoadPdfError},
};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Arc,
};
pub struct Pdf {
    doc: hayro_syntax::Pdf,
    sizes: Vec<(f32, f32)>,
}
impl Pdf {
    pub fn open(path: &Path, password: Arc<str>) -> Result<Self, Closed> {
        const LIMIT: u64 = 64 << 20;
        let file = File::open(path)?;
        if file.metadata()?.len() > LIMIT {
            return Err(Closed::Unreadable);
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(Closed::Unreadable);
        }
        let doc = hayro_syntax::Pdf::new_with_password(Arc::new(bytes), &password).map_err(
            |e| match e {
                LoadPdfError::Decryption(DecryptionError::PasswordProtected) => Closed::Locked,
                _ => Closed::Unreadable,
            },
        )?;
        let sizes: Vec<_> = doc
            .pages()
            .iter()
            .take(20001)
            .map(|p| sane(p.render_dimensions()))
            .collect();
        if sizes.is_empty() || sizes.len() > 20000 {
            return Err(Closed::Unreadable);
        }
        Ok(Self { doc, sizes })
    }
    pub fn sizes(&self) -> &[(f32, f32)] {
        &self.sizes
    }
    pub fn draw(&self, index: usize, width: u32) -> io::Result<(u32, Vec<u8>)> {
        let page = self
            .doc
            .pages()
            .get(index)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let mut bitmap = render(
            page,
            self.sizes[index],
            width,
            &RenderCache::new(),
            &InterpreterSettings::default(),
        )?;
        Ok((
            bitmap.width().into(),
            bitmap.data_as_u8_slice_mut().to_vec(),
        ))
    }
    pub fn words(&self, index: usize) -> io::Result<Words> {
        let page = self
            .doc
            .pages()
            .get(index)
            .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(pdf_text::read(
            page,
            &InterpreterCache::new(),
            &InterpreterSettings::default(),
        ))
    }
    pub fn links(&self, index: usize) -> io::Result<Vec<Link>> {
        let page = self
            .doc
            .pages()
            .get(index)
            .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(Finder::new(&self.doc).links(page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_opens_and_draws_the_same_locked_document_as_the_worker() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/locked.pdf");
        assert_eq!(Pdf::open(&path, "".into()).err(), Some(Closed::Locked));
        let pdf = Pdf::open(&path, "open sesame".into()).unwrap();
        assert!(!pdf.sizes().is_empty());
        let words = pdf.words(0).unwrap();
        assert_eq!(words.text(0..words.len()), "Hello there");
        assert!(pdf.links(0).is_ok());
        let (width, bytes) = pdf.draw(0, 180).unwrap();
        assert_eq!(width, 180);
        assert!(!bytes.is_empty());
        assert!(pdf.draw(5, 180).is_err());
    }
}
