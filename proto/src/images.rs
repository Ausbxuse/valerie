//! Images sent with a message: how their files ride in the prompt (the old hub's
//! `IMAGE_HEADER` block, which Claude Code opens) and how a bubble reads them back out.

/// The line before the image files appended to a sent message.
pub const IMAGE_HEADER: &str = "Attached images (open these files to view them):";

/// The largest image the server keeps (the old hub's limit).
pub const IMAGE_MAX: usize = 3 * 1024 * 1024;

/// The message as typed into the agent: `text`, then each image file under the header.
/// With no text, a plain request to look.
pub fn with_images(text: &str, paths: &[String]) -> String {
    if paths.is_empty() {
        return text.to_owned();
    }
    let words = text.trim_end();
    let words = if words.trim().is_empty() {
        "Please look at the attached images."
    } else {
        words
    };
    format!("{words}\n\n{IMAGE_HEADER}\n{}", paths.join("\n"))
}

/// A message's caption and the absolute image files listed under the header (the text
/// unchanged when it has none).
pub fn attached_images(text: &str) -> (String, Vec<String>) {
    let Some(at) = text.rfind(IMAGE_HEADER) else {
        return (text.to_owned(), Vec::new());
    };
    let paths: Vec<String> = text[at + IMAGE_HEADER.len()..]
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(str::to_owned)
        .collect();
    if paths.is_empty() {
        return (text.to_owned(), Vec::new());
    }
    (text[..at].trim_end().to_owned(), paths)
}

/// The file name the server keeps an image under: a hash of its bytes, so the same picture
/// sent twice is one file; `None` for bytes that aren't a PNG, JPEG, GIF or WebP.
pub fn image_name(bytes: &[u8]) -> Option<String> {
    let ext = image_ext(bytes)?;
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    Some(format!("{hash:016x}.{ext}"))
}

/// The image format from its first bytes.
pub fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Whether `name` could be one `image_name` made (no path, nothing to climb out with).
pub fn is_image_name(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else {
        return false;
    };
    stem.len() == 16
        && stem.bytes().all(|b| b.is_ascii_hexdigit())
        && matches!(ext, "png" | "jpg" | "gif" | "webp")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_ride_under_the_header_and_come_back_out() {
        let paths = vec!["/c/a.png".to_owned(), "/c/b.jpg".to_owned()];
        let sent = with_images("Look at this  \n", &paths);
        assert_eq!(
            sent,
            format!("Look at this\n\n{IMAGE_HEADER}\n/c/a.png\n/c/b.jpg")
        );
        assert_eq!(
            attached_images(&sent),
            ("Look at this".into(), paths.clone())
        );
        let bare = with_images(" ", &paths[..1]);
        assert!(bare.starts_with("Please look at the attached images.\n\n"));
        assert_eq!(with_images("hi", &[]), "hi");
        assert_eq!(attached_images("plain"), ("plain".into(), vec![]));
        let no_files = format!("x\n{IMAGE_HEADER}\nnot a path");
        assert_eq!(attached_images(&no_files).1, Vec::<String>::new());
    }

    #[test]
    fn names_hash_the_bytes_and_refuse_what_isnt_an_image() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        let name = image_name(png).unwrap();
        assert!(name.ends_with(".png") && is_image_name(&name));
        assert_eq!(image_name(png), Some(name));
        assert_eq!(image_name(&[0xff, 0xd8, 0xff, 0]).unwrap().len(), 20);
        assert_eq!(image_name(b"hello"), None);
        for bad in [
            "../x.png",
            "0123456789abcdef.exe",
            "a.png",
            "0123456789abcdeg.png",
        ] {
            assert!(!is_image_name(bad), "{bad}");
        }
    }
}
