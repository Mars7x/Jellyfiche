//! PDFs through the worker, as the app has them drawn.
use jellyfiche_core::{
    media::{Decoder, Rendition},
    pdf::{Closed, Pdf},
    pdf_links::Leads,
};
use std::path::{Path, PathBuf};

fn worker() -> PathBuf {
    env!("CARGO_BIN_EXE_jellyfiche-preview-worker").into()
}
/// A PDF with a page for each size, each filled with one colour.
fn pdf(pages: &[(u32, u32, &str)]) -> Vec<u8> {
    let drawings: Vec<_> = pages
        .iter()
        .map(|(width, height, colour)| {
            let drawing = format!("{colour} rg 0 0 {width} {height} re f");
            (*width, *height, drawing)
        })
        .collect();
    drawn(&drawings)
}
/// A PDF with a page for each size, drawn as each says, in Helvetica.
fn drawn(pages: &[(u32, u32, String)]) -> Vec<u8> {
    let kids: String = (0..pages.len())
        .map(|n| format!("{} 0 R ", 3 + 2 * n))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()),
    ];
    for (n, (width, height, drawing)) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] \
             /Resources << /Font << /F << /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
             /Encoding /WinAnsiEncoding >> >> >> /Contents {} 0 R >>",
            4 + 2 * n
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{drawing}\nendstream",
            drawing.len()
        ));
    }
    file(&objects)
}
/// A PDF of these objects, the first of them its root.
fn file(objects: &[String]) -> Vec<u8> {
    let mut file = "%PDF-1.4\n".to_owned();
    let mut index = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (n, object) in objects.iter().enumerate() {
        index += &format!("{:010} 00000 n \n", file.len());
        file += &format!("{} 0 obj\n{object}\nendobj\n", n + 1);
    }
    let start = file.len();
    file += &index;
    file += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
        objects.len() + 1
    );
    file.into_bytes()
}
fn open(folder: &Path, bytes: &[u8]) -> Result<Pdf, Closed> {
    let path = folder.join("a.pdf");
    std::fs::write(&path, bytes).unwrap();
    Pdf::open(worker(), &path, "".into())
}

#[test]
fn pages_are_drawn_at_the_width_asked_for_in_any_order() {
    let folder = tempfile::tempdir().unwrap();
    let bytes = pdf(&[(200, 300, "1 0 0"), (400, 100, "0 0 1")]);
    let mut pdf = open(folder.path(), &bytes).unwrap();
    assert_eq!(pdf.sizes(), [(200., 300.), (400., 100.)]);
    for (page, wide, size, colour) in [
        (1, 801, (801, 200), [255, 0, 0, 255]),
        (0, 100, (100, 150), [0, 0, 255, 255]),
        (0, 333, (333, 500), [0, 0, 255, 255]),
    ] {
        let frame = pdf.draw(page, wide).unwrap();
        assert_eq!(frame.dimensions(), size);
        let (width, height) = size;
        let middle = ((height / 2 * width + width / 2) * 4) as usize;
        assert_eq!(frame.bgra8()[middle..middle + 4], colour);
    }
}
#[test]
fn a_pdfs_picture_is_its_first_page() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.pdf");
    std::fs::write(&path, pdf(&[(200, 400, "1 0 0"), (400, 100, "0 0 1")])).unwrap();
    let decoder = Decoder::new(worker());
    // Large previews bypass the user's thumbnail cache.
    let page = decoder.decode(&path, Rendition::LargePreview, || false);
    let page = page.unwrap();
    let (width, height) = page.dimensions();
    assert_eq!(height, width * 2);
    assert_eq!(page.bgra8()[..4], [0, 0, 255, 255]);
    std::fs::write(&path, "hello").unwrap();
    let nothing = decoder.decode(&path, Rendition::LargePreview, || false);
    assert!(nothing.is_err());
}
#[test]
fn a_page_that_fails_costs_no_other() {
    let folder = tempfile::tempdir().unwrap();
    let mut pdf = open(folder.path(), &pdf(&[(200, 300, "1 0 0")])).unwrap();
    assert!(pdf.draw(5, 100).is_err());
    assert!(pdf.draw(0, 100).is_ok());
}
#[test]
fn a_page_of_an_absurd_size_is_still_a_sane_picture() {
    let folder = tempfile::tempdir().unwrap();
    let mut pdf = open(
        folder.path(),
        &pdf(&[(2, 14_000, "1 0 0"), (0, 0, "1 0 0")]),
    )
    .unwrap();
    for page in 0..2 {
        let (width, height) = pdf.draw(page, 1800).unwrap().dimensions();
        assert!(width * height <= 24_100_000 && height <= 16_000);
    }
}
#[test]
fn what_isnt_a_pdf_says_so() {
    let folder = tempfile::tempdir().unwrap();
    for bytes in [&b""[..], b"hello", b"%PDF-1.7\n%%EOF"] {
        assert_eq!(open(folder.path(), bytes).err(), Some(Closed::Unreadable));
    }
    let nowhere = folder.path().join("none.pdf");
    assert_eq!(
        Pdf::open(worker(), &nowhere, "".into()).err(),
        Some(Closed::Unreadable)
    );
}
#[test]
fn a_damaged_pdf_never_hangs_or_brings_the_app_down() {
    let folder = tempfile::tempdir().unwrap();
    let whole = pdf(&[(200, 300, "1 0 0"), (400, 100, "0 0 1")]);
    for at in (0..whole.len()).step_by(29) {
        let mut hurt = whole.clone();
        hurt[at] ^= 0x15;
        for bytes in [&hurt[..], &whole[..at]] {
            if let Ok(mut pdf) = open(folder.path(), bytes) {
                for page in 0..pdf.sizes().len() {
                    let _ = pdf.draw(page, 50);
                    let _ = pdf.words(page);
                    let _ = pdf.links(page);
                }
            }
        }
    }
}
#[test]
fn a_pages_text_is_read_where_its_seen() {
    let folder = tempfile::tempdir().unwrap();
    let drawing = "BT /F 20 Tf 50 250 Td (Hello there) Tj 0 -30 Td (Again) Tj ET".to_owned();
    // As a scan's text is once it has been recognized: there, but not seen.
    let hidden = "BT 3 Tr /F 20 Tf 50 250 Td (Hidden) Tj ET".to_owned();
    let bytes = drawn(&[(200, 300, drawing), (200, 300, hidden)]);
    let mut pdf = open(folder.path(), &bytes).unwrap();
    let words = pdf.words(0).unwrap();
    assert_eq!(words.text(0..words.len()), "Hello there\nAgain");
    let area = words.areas(0..11)[0];
    assert!((area.left - 50.).abs() < 1., "{area:?}");
    // Its baseline is 250 up from the foot of the page.
    assert!(area.top < 50. && area.top > 30. && area.bottom > 50. && area.bottom < 60.);
    assert!((area.right - area.left - 98.).abs() < 6., "{area:?}");
    assert_eq!(words.text(words.word(60., 45.)), "Hello");
    // Drawing goes on as before.
    assert!(pdf.draw(0, 100).is_ok());
    let words = pdf.words(1).unwrap();
    assert_eq!(words.text(0..words.len()), "Hidden");
    assert!(pdf.words(2).is_err());
}
/// A PDF whose one page is a picture of another's.
fn scan(page: &jellyfiche_core::media::Frame, (width, height): (u32, u32)) -> Vec<u8> {
    let (wide, tall) = page.dimensions();
    let mut file = format!(
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] \
         /Resources << /XObject << /I 5 0 R >> >> /Contents 4 0 R >>\nendobj\n"
    )
    .into_bytes();
    let drawing = format!("q {width} 0 0 {height} 0 0 cm /I Do Q");
    let length = drawing.len();
    file.extend(
        format!(
            "4 0 obj\n<< /Length {length} >>\nstream\n{drawing}\nendstream\nendobj\n\
             5 0 obj\n<< /Type /XObject /Subtype /Image /Width {wide} /Height {tall} \
             /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>\nstream\n",
            wide * tall
        )
        .bytes(),
    );
    file.extend(page.bgra8().iter().step_by(4));
    file.extend(b"\nendstream\nendobj\ntrailer\n<< /Size 6 /Root 1 0 R >>\n%%EOF\n");
    file
}
#[test]
fn a_scans_text_is_read_where_its_seen() {
    let folder = tempfile::tempdir().unwrap();
    // The second line leans, as one does on a page put down askew.
    let drawing = "BT /F 20 Tf 50 250 Td (Hello there, 42) Tj ET \
                   BT /F 14 Tf 1 0.03 -0.03 1 50 180 Tm (Read from a picture) Tj ET";
    let bytes = drawn(&[(300, 300, drawing.to_owned()), (300, 300, String::new())]);
    let mut pdf = open(folder.path(), &bytes).unwrap();
    let (page, blank) = (pdf.draw(0, 1200).unwrap(), pdf.draw(1, 1200).unwrap());

    let mut pdf = open(folder.path(), &scan(&page, (300, 300))).unwrap();
    assert!(pdf.words(0).unwrap().is_empty());
    let words = pdf.scanned(0).unwrap();
    assert_eq!(
        words.text(0..words.len()),
        "Hello there, 42\nRead from a picture"
    );
    assert_eq!(words.text(words.word(60., 45.)), "Hello");
    assert_eq!(words.text(words.word(115., 45.)), "there");
    let area = words.areas(0..5)[0];
    assert!((area.left - 50.).abs() < 4., "{area:?}");
    assert!((area.right - 97.).abs() < 5., "{area:?}");
    assert!(area.top < 38. && area.bottom > 49., "{area:?}");
    // It goes on drawing.
    assert!(pdf.draw(0, 100).is_ok());
    assert!(pdf.scanned(1).is_err());

    let mut pdf = open(folder.path(), &scan(&blank, (300, 300))).unwrap();
    assert!(pdf.scanned(0).unwrap().is_empty());
}

#[test]
fn links_lead_to_the_web_and_to_other_pages() {
    let page =
        |more: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] {more} >>");
    let link = |at: u32, leads: &str| {
        format!(
            "<< /Subtype /Link /Rect [20 {} 80 {at}] {leads} >>",
            at - 20
        )
    };
    let links = [
        link(290, "/A << /S /URI /URI (https://example.com/a) >>"),
        link(260, "/Dest [4 0 R /XYZ 0 100 0]"),
        link(230, "/A << /S /GoTo /D (chapter) >>"),
        link(200, "/Dest /old"),
        // None of these is followed.
        link(170, "/A << /S /Launch /F (/bin/sh) >>"),
        link(140, "/A << /S /URI /URI (file:///etc/passwd) >>"),
        link(
            110,
            "/F 2 /A << /S /URI /URI (https://example.com/hidden) >>",
        ),
        link(80, "/Dest (nowhere)"),
    ];
    let bytes = file(&[
        "<< /Type /Catalog /Pages 2 0 R /Dests << /old [0 /Fit] >> \
         /Names << /Dests << /Kids [5 0 R] >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(&format!("/Annots [{}]", links.join(" "))),
        page("/Rotate 90"),
        // It's in itself too, which mustn't go on for ever.
        "<< /Kids [5 0 R] /Names [(chapter) << /D [4 0 R /FitH 40] >>] >>".to_owned(),
    ]);
    let folder = tempfile::tempdir().unwrap();
    let mut pdf = open(folder.path(), &bytes).unwrap();
    let links = pdf.links(0).unwrap();
    let leads: Vec<_> = links.iter().map(|link| link.leads.clone()).collect();
    let Leads::Page(1, Some(down)) = leads[1] else {
        panic!("{leads:?}");
    };
    // On a page that's turned, its left is what's at the top.
    assert!(down.abs() < 1., "{down}");
    assert_eq!(leads[0], Leads::Web("https://example.com/a".into()));
    assert!(matches!(leads[2], Leads::Page(1, Some(_))), "{leads:?}");
    assert_eq!(leads[3], Leads::Page(0, None));
    assert_eq!(leads.len(), 4, "{leads:?}");
    let area = links[0].area;
    assert_eq!((area.left, area.right), (20., 80.));
    assert_eq!((area.top, area.bottom), (10., 30.));
    assert!(pdf.links(1).unwrap().is_empty());
    assert!(pdf.links(2).is_err());
    // Drawing goes on as before.
    assert!(pdf.draw(0, 100).is_ok());
}
#[test]
fn a_locked_pdf_opens_with_its_password_only() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/locked.pdf");
    let open = |password: &str| Pdf::open(worker(), &path, password.into());
    for wrong in ["", "Open sesame", &"long".repeat(1000)] {
        assert_eq!(open(wrong).err(), Some(Closed::Locked), "{wrong}");
    }
    let mut pdf = open("open sesame").unwrap();
    assert!(pdf.draw(5, 100).is_err());
    let words = pdf.words(0).unwrap();
    assert_eq!(words.text(0..words.len()), "Hello there");
}
