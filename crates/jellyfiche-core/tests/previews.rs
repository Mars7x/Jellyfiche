use jellyfiche_core::media::{Decoder, Rendition};
use std::{io, path::PathBuf};

#[test]
fn a_frontend_can_decode_through_the_standalone_worker() {
    let decoder = Decoder::new(PathBuf::from(env!(
        "CARGO_BIN_EXE_jellyfiche-preview-worker"
    )));
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/red.png");
    // Large previews bypass the user's thumbnail cache.
    let frame = decoder
        .decode(&fixture, Rendition::LargePreview, || false)
        .unwrap();
    let (width, height) = frame.dimensions();
    assert_eq!(frame.bgra8().len(), (width * height * 4) as usize);
    assert!(
        frame
            .bgra8()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [0, 0, 255, 255])
    );
    assert_eq!(
        decoder
            .decode(&fixture, Rendition::LargePreview, || true)
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
}

#[test]
fn a_replaced_file_is_decoded_afresh() {
    let decoder = Decoder::new(PathBuf::from(env!(
        "CARGO_BIN_EXE_jellyfiche-preview-worker"
    )));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("picture.png");
    let replacement = directory.path().join("new.png");
    let write = |path, color| {
        image::RgbaImage::from_pixel(8, 8, image::Rgba(color))
            .save(path)
            .unwrap()
    };
    // Large previews bypass the user's thumbnail cache.
    let decode = || {
        decoder
            .decode(&path, Rendition::LargePreview, || false)
            .unwrap()
    };
    write(&path, [255, 0, 0, 255]);
    assert_eq!(&decode().bgra8()[..4], &[0, 0, 255, 255]);
    write(&replacement, [0, 0, 255, 255]);
    std::fs::rename(replacement, &path).unwrap();
    assert_eq!(&decode().bgra8()[..4], &[255, 0, 0, 255]);
}

#[test]
fn a_picture_zoomed_into_has_the_detail_quick_look_leaves_out() {
    let decoder = Decoder::new(PathBuf::from(env!(
        "CARGO_BIN_EXE_jellyfiche-preview-worker"
    )));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("photo.png");
    let decode = |rendition| {
        let frame = decoder.decode(&path, rendition, || false).unwrap();
        frame.dimensions()
    };
    // A phone's 12 megapixels, and more than is ever kept.
    for (size, full) in [((4032, 3024), (4032, 3024)), ((5000, 1000), (4096, 819))] {
        image::GrayImage::new(size.0, size.1).save(&path).unwrap();
        assert_eq!(decode(Rendition::LargePreview).0, 2048);
        assert_eq!(decode(Rendition::FullPreview), full);
    }
}
