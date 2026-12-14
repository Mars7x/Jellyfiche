//! Bounded local-file clipboard format. GNOME cut intent supplements URI lists.
use skaera::ClipboardItem;
use std::{io, path::PathBuf};
#[derive(Clone, Debug, PartialEq)]
pub struct Files {
    pub items: Vec<(PathBuf, Option<u64>)>,
    pub cut: bool,
}
impl Files {
    pub fn clipboard(&self) -> io::Result<ClipboardItem> {
        if self.items.is_empty() || self.items.len() > 1024 {
            return Err(io::Error::other("Select 1–1024 items"));
        }
        let mut text = String::new();
        for (path, _) in &self.items {
            let uri = url::Url::from_file_path(path)
                .map_err(|_| io::Error::other("Only local absolute paths can be copied"))?;
            text.push_str(uri.as_str());
            text.push_str("\r\n");
            if text.len() > 1024 * 1024 {
                return Err(io::Error::other("Clipboard file list is too large"));
            }
        }
        Ok(ClipboardItem::new_string_with_metadata(
            text,
            if self.cut {
                "skaera:files:cut"
            } else {
                "skaera:files:copy"
            }
            .into(),
        ))
    }
    pub fn read(item: &ClipboardItem) -> io::Result<Self> {
        let text = item
            .text()
            .ok_or_else(|| io::Error::other("Clipboard does not contain local files"))?;
        if text.len() > 1024 * 1024 {
            return Err(io::Error::other("Clipboard file list is too large"));
        }
        let mut items = Vec::new();
        for line in text
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            if items.len() == 1024 {
                return Err(io::Error::other("Clipboard contains too many files"));
            }
            let path = url::Url::parse(line)
                .ok()
                .filter(|u| u.scheme() == "file")
                .and_then(|u| u.to_file_path().ok())
                .ok_or_else(|| io::Error::other("Clipboard does not contain local file URIs"))?;
            if !items.iter().any(|(p, _)| *p == path) {
                items.push((path, None));
            }
        }
        if items.is_empty() {
            return Err(io::Error::other("Clipboard file list is empty"));
        }
        Ok(Self {
            items,
            cut: item.metadata().is_some_and(|m| m == "skaera:files:cut"),
        })
    }
    pub fn same_payload(&self, other: &Self) -> bool {
        self.cut == other.cut
            && self
                .items
                .iter()
                .map(|i| &i.0)
                .eq(other.items.iter().map(|i| &i.0))
    }
}

#[derive(Clone, Debug)]
pub enum Payload {
    Files(Files),
    Data {
        bytes: Vec<u8>,
        extension: &'static str,
        stem: &'static str,
    },
}
pub fn available(item: &ClipboardItem) -> bool {
    if item
        .metadata()
        .is_some_and(|m| m == "skaera:files:cut" || m == "skaera:files:copy")
    {
        return Files::read(item).is_ok();
    }
    if let Some(image) = item.entries().iter().find_map(|e| match e {
        skaera::ClipboardEntry::Image(i) => Some(i),
        _ => None,
    }) {
        return !image.bytes().is_empty() && image.bytes().len() <= 64 << 20;
    }
    item.text()
        .is_some_and(|s| !s.is_empty() && s.len() <= 16 << 20)
}
pub fn payload(item: &ClipboardItem) -> io::Result<Payload> {
    // Only explicit file-list offers authorize filesystem operations. A copied
    // URL or plain text that resembles a path is saved as text, never executed.
    if item
        .metadata()
        .is_some_and(|m| m == "skaera:files:cut" || m == "skaera:files:copy")
    {
        return Files::read(item).map(Payload::Files);
    }
    if let Some(image) = item.entries().iter().find_map(|e| match e {
        skaera::ClipboardEntry::Image(image) => Some(image),
        _ => None,
    }) {
        if image.bytes().is_empty() || image.bytes().len() > 64 << 20 {
            return Err(io::Error::other(
                "Clipboard image is empty or exceeds 64 MiB",
            ));
        }
        let extension = match image.format() {
            skaera::ImageFormat::Png => "png",
            skaera::ImageFormat::Jpeg => "jpg",
            skaera::ImageFormat::Webp => "webp",
            skaera::ImageFormat::Gif => "gif",
            skaera::ImageFormat::Svg => "svg",
            skaera::ImageFormat::Bmp => "bmp",
            skaera::ImageFormat::Tiff => "tiff",
        };
        return Ok(Payload::Data {
            bytes: image.bytes().to_vec(),
            extension,
            stem: "Pasted image",
        });
    }
    let text = item
        .text()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| io::Error::other("Clipboard is empty or has no supported content"))?;
    if text.len() > 16 << 20 {
        return Err(io::Error::other("Clipboard text exceeds 16 MiB"));
    }
    Ok(Payload::Data {
        bytes: text.into_bytes(),
        extension: if item
            .metadata()
            .is_some_and(|m| m == "skaera:clipboard:html")
        {
            "html"
        } else {
            "txt"
        },
        stem: "Pasted text",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uri_roundtrip_preserves_names_and_rejects_remote_and_plain_text() {
        use std::os::unix::ffi::OsStringExt;
        let files = Files {
            items: vec![(
                PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/name #\n\xff".to_vec())),
                Some(7),
            )],
            cut: true,
        };
        assert!(files.same_payload(&Files::read(&files.clipboard().unwrap()).unwrap()));
        for text in [
            "/tmp/plain",
            "file://remote/share/file",
            "https://example.com/x",
            "",
        ] {
            assert!(Files::read(&ClipboardItem::new_string(text.into())).is_err());
        }
    }
}

#[cfg(test)]
mod payload_tests {
    use super::*;
    #[test]
    fn text_urls_images_and_empty_are_distinguished() {
        for text in [
            "hello\r\nworld",
            "https://example.invalid/image.png",
            "file:///tmp/just-text",
            " ",
        ] {
            let Payload::Data {
                bytes, extension, ..
            } = payload(&ClipboardItem::new_string(text.into())).unwrap()
            else {
                panic!()
            };
            assert_eq!(bytes, text.as_bytes());
            assert_eq!(extension, "txt");
        }
        assert!(payload(&ClipboardItem::new_string(String::new())).is_err());
        let bytes = include_bytes!("../tests/fixtures/red.png").to_vec();
        let item = ClipboardItem::new_image(&skaera::Image::from_bytes(
            skaera::ImageFormat::Png,
            bytes.clone(),
        ));
        let Payload::Data {
            bytes: copied,
            extension,
            ..
        } = payload(&item).unwrap()
        else {
            panic!()
        };
        assert_eq!(bytes, copied);
        assert_eq!(extension, "png");
        let files = Files {
            items: vec![("/tmp/file".into(), None)],
            cut: true,
        };
        assert!(matches!(
            payload(&files.clipboard().unwrap()).unwrap(),
            Payload::Files(Files { cut: true, .. })
        ));
    }
}
