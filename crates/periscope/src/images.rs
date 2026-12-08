//! Images embedded in PR descriptions and comments.
//!
//! Attachments to private repositories are only readable through the
//! short-lived signed URLs GitHub puts in a body's rendered HTML, so the
//! client registers those and the Markdown's attachment URLs are fetched
//! through them. No image request ever carries the GitHub token.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use gpui::{App, Image, ImageCacheError, ImageFormat, ImageSource, RenderImage, SharedUri, Window};

pub const MAX_BYTES: u64 = 10 * 1024 * 1024;

enum Entry {
    Loading,
    Ready(Arc<RenderImage>),
    /// Holds the URL that failed, so a newer signed URL is tried again.
    Failed(String),
}

#[derive(Default)]
struct Cache {
    signed: HashMap<String, String>,
    // ponytail: decoded images are kept for the life of the app; evict if memory matters.
    images: HashMap<String, Entry>,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
});

/// Registers the signed attachment URLs found in a body's `body_html`.
pub fn remember(body_html: &str) {
    let mut cache = CACHE.lock().unwrap();
    for (id, url) in signed_urls(body_html) {
        cache.signed.insert(id, url);
    }
}

#[cfg(test)]
pub(crate) fn signed_url(id: &str) -> Option<String> {
    CACHE.lock().unwrap().signed.get(id).cloned()
}

/// The resolver for `TextView::image_source`.
pub fn source(uri: &SharedUri) -> ImageSource {
    let uri = uri.to_string();
    ImageSource::Custom(Arc::new(move |window, cx| load(&uri, window, cx)))
}

fn load(
    uri: &str,
    window: &mut Window,
    cx: &mut App,
) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    let mut cache = CACHE.lock().unwrap();
    let target = attachment_id(uri)
        .and_then(|id| cache.signed.get(id))
        .cloned()
        .unwrap_or_else(|| uri.to_string());
    match cache.images.get(uri) {
        Some(Entry::Ready(image)) => return Some(Ok(image.clone())),
        Some(Entry::Loading) => return None,
        Some(Entry::Failed(url)) if *url == target => return Some(Err(failure("unavailable"))),
        _ => {}
    }
    if !target.starts_with("https://") {
        return Some(Err(failure("not https")));
    }
    cache.images.insert(uri.to_string(), Entry::Loading);
    drop(cache);

    let svg = cx.svg_renderer();
    let uri = uri.to_string();
    window
        .spawn(cx, async move |cx| {
            let url = target.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move {
                    let bytes = fetch(&url)?;
                    let format = format_of(&bytes).ok_or("unsupported image format")?;
                    Image::from_bytes(format, bytes)
                        .to_image_data(svg)
                        .map_err(|e| e.to_string())
                })
                .await;
            let entry = match decoded {
                Ok(image) => Entry::Ready(image),
                Err(e) => {
                    eprintln!("periscope: image {uri}: {e}");
                    Entry::Failed(target)
                }
            };
            CACHE.lock().unwrap().images.insert(uri, entry);
            cx.update(|window, _| window.refresh()).ok();
        })
        .detach();
    None
}

fn failure(why: &str) -> ImageCacheError {
    ImageCacheError::Io(Arc::new(io::Error::other(why.to_string())))
}

/// Fetches an image without credentials, reading at most [`MAX_BYTES`].
pub fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let mut resp = AGENT
        .get(url)
        .header("User-Agent", "periscope")
        .call()
        .map_err(|e| e.to_string())?;
    resp.body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

pub fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    let head = &bytes[..bytes.len().min(256)];
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start();
    if head.starts_with(b"\x89PNG") {
        Some(ImageFormat::Png)
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageFormat::Jpeg)
    } else if head.starts_with(b"GIF8") {
        Some(ImageFormat::Gif)
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        Some(ImageFormat::Webp)
    } else if text.starts_with("<svg") || text.starts_with("<?xml") {
        Some(ImageFormat::Svg)
    } else {
        None
    }
}

/// The attachment UUID of a `https://github.com/.../assets/<uuid>` URL.
pub fn attachment_id(url: &str) -> Option<&str> {
    let path = url.strip_prefix("https://github.com/")?;
    let path = path.split(['?', '#']).next()?;
    if !path.contains("assets/") {
        return None;
    }
    path.rsplit('/').next().filter(|id| is_uuid(id))
}

/// `(uuid, signed URL)` for each private attachment `<img>` in rendered HTML.
pub fn signed_urls(html: &str) -> Vec<(String, String)> {
    html.split("src=\"")
        .skip(1)
        .filter_map(|rest| {
            let url = rest.split('"').next()?.replace("&amp;", "&");
            let file = url
                .strip_prefix("https://private-user-images.githubusercontent.com/")?
                .split('?')
                .next()?
                .rsplit('/')
                .next()?;
            let stem = file.split('.').next()?;
            let id = stem.get(stem.len().checked_sub(36)?..)?;
            is_uuid(id).then(|| (id.to_string(), url.clone()))
        })
        .collect()
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::Matcher;

    const ID: &str = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";

    #[test]
    fn attachment_ids_come_from_github_asset_urls() {
        let new = format!("https://github.com/user-attachments/assets/{ID}");
        let old = format!("https://github.com/o/r/assets/123/{ID}");
        assert_eq!(attachment_id(&new), Some(ID));
        assert_eq!(attachment_id(&old), Some(ID));
        assert_eq!(
            attachment_id(&format!("https://example.com/user-attachments/assets/{ID}")),
            None
        );
        assert_eq!(
            attachment_id(&format!("http://github.com/user-attachments/assets/{ID}")),
            None
        );
        assert_eq!(
            attachment_id("https://github.com/user-attachments/assets/nope"),
            None
        );
    }

    #[test]
    fn signed_urls_are_read_from_rendered_html() {
        let html = format!(
            r#"<p><a href="x"><img src="https://private-user-images.githubusercontent.com/1/2-{ID}.png?jwt=a.b&amp;c=d" alt="s"></a>
            <img src="https://camo.githubusercontent.com/abc" data-canonical-src="https://example.com/x.png">
            <img src="https://evil.example/2-{ID}.png"></p>"#
        );
        assert_eq!(
            signed_urls(&html),
            vec![(
                ID.to_string(),
                format!(
                    "https://private-user-images.githubusercontent.com/1/2-{ID}.png?jwt=a.b&c=d"
                )
            )]
        );
    }

    #[test]
    fn formats_are_sniffed() {
        assert_eq!(format_of(b"\x89PNG\r\n"), Some(ImageFormat::Png));
        assert_eq!(
            format_of(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(format_of(b"GIF89a"), Some(ImageFormat::Gif));
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageFormat::Webp));
        assert_eq!(format_of(b"  <svg xmlns=''/>"), Some(ImageFormat::Svg));
        assert_eq!(format_of(b"<html>"), None);
    }

    #[test]
    fn image_requests_carry_no_credentials_even_across_redirects() {
        let mut server = mockito::Server::new();
        let redirect = server
            .mock("GET", "/a.png")
            .match_header("authorization", Matcher::Missing)
            .with_status(302)
            .with_header("location", &format!("{}/b.png", server.url()))
            .create();
        let image = server
            .mock("GET", "/b.png")
            .match_header("authorization", Matcher::Missing)
            .match_header("cookie", Matcher::Missing)
            .with_body(b"\x89PNG")
            .create();
        assert_eq!(
            fetch(&format!("{}/a.png", server.url())).unwrap(),
            b"\x89PNG"
        );
        redirect.assert();
        image.assert();
    }

    #[test]
    fn oversized_images_are_refused() {
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/big.png")
            .with_body(vec![0u8; MAX_BYTES as usize + 1])
            .create();
        assert!(fetch(&format!("{}/big.png", server.url())).is_err());
    }
}
