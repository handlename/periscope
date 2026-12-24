//! Images embedded in PR descriptions and comments.
//!
//! Attachments to private repositories are only readable through the
//! short-lived signed URLs GitHub puts in a body's rendered HTML, so the
//! client registers those and the Markdown's attachment URLs are fetched
//! through them. Files of a repository are read through the GitHub API, which
//! also serves private ones. The token goes to that API only, never to the
//! host an image names.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use gpui::{
    App, Global, Image, ImageCacheError, ImageFormat, ImageSource, RenderImage, SharedUri, Window,
};

use crate::github::{GitHubClient, GitHubError};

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

struct Client(Option<GitHubClient>);

impl Global for Client {}

/// Sets the client that reads images kept in repositories. Images that failed
/// under the old one are tried again.
pub fn set_client(client: Option<GitHubClient>, cx: &mut App) {
    cx.set_global(Client(client));
    CACHE
        .lock()
        .unwrap()
        .images
        .retain(|_, entry| !matches!(entry, Entry::Failed(_)));
}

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
    let client = cx.try_global::<Client>().and_then(|c| c.0.clone());
    let uri = uri.to_string();
    window
        .spawn(cx, async move |cx| {
            let url = target.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move {
                    let bytes = read(client.as_ref(), &url)?;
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

/// The image at `url`: through the API when it is a file of a repository, and
/// otherwise, or when the API does not give it, from `url` itself.
fn read(client: Option<&GitHubClient>, url: &str) -> Result<Vec<u8>, String> {
    let (Some(client), Some(file)) = (client, RepoFile::parse(url)) else {
        return fetch(url);
    };
    file.read(client)
        .or_else(|api| fetch(url).map_err(|e| format!("{e} (GitHub API: {api})")))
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

/// A file of a repository, as the URL of an image names it.
#[derive(Debug, PartialEq, Eq)]
struct RepoFile {
    owner: String,
    repo: String,
    /// The revision and the path, percent-encoded. Where one ends and the
    /// other starts cannot be told when a branch has a `/` in its name.
    rev_and_path: String,
}

/// The most parts a branch name is taken to have.
const MAX_REV_PARTS: usize = 8;

impl RepoFile {
    /// Reads `https://github.com/OWNER/REPO/{blob,raw}/REV/PATH` and
    /// `https://raw.githubusercontent.com/OWNER/REPO/REV/PATH`.
    fn parse(url: &str) -> Option<RepoFile> {
        let url = url.split(['?', '#']).next()?;
        let (rest, web) = match url.strip_prefix("https://github.com/") {
            Some(rest) => (rest, true),
            None => (
                url.strip_prefix("https://raw.githubusercontent.com/")?,
                false,
            ),
        };
        let (owner, rest) = rest.split_once('/')?;
        let (repo, mut rest) = rest.split_once('/')?;
        if web {
            rest = rest
                .strip_prefix("blob/")
                .or_else(|| rest.strip_prefix("raw/"))?;
        }
        // The parts go into an API URL, so none may step out of the file's
        // place there.
        let ok = |s: &str| {
            let s = s.to_ascii_lowercase().replace("%2e", ".");
            !matches!(s.as_str(), "" | "." | "..")
                && !["\\", "%2f", "%5c"].iter().any(|bad| s.contains(bad))
        };
        (rest.contains('/') && [owner, repo].into_iter().chain(rest.split('/')).all(ok)).then(
            || RepoFile {
                owner: encode(owner),
                repo: encode(repo),
                rev_and_path: encode(rest),
            },
        )
    }

    /// Takes one more part as the revision each time the API finds nothing.
    /// No repository has both a branch `a` and a branch `a/b`, so the first
    /// hit is the file.
    fn read(&self, client: &GitHubClient) -> Result<Vec<u8>, GitHubError> {
        let mut last = None;
        for (at, _) in self.rev_and_path.match_indices('/').take(MAX_REV_PARTS) {
            let (rev, path) = (&self.rev_and_path[..at], &self.rev_and_path[at + 1..]);
            match client.file_bytes(&self.owner, &self.repo, path, rev, MAX_BYTES) {
                Err(e @ GitHubError::Status { status: 404, .. }) => last = Some(e),
                done => return done,
            }
        }
        Err(last.unwrap_or_else(|| GitHubError::Decode("not a file".into())))
    }
}

/// `s` with the characters that cannot stand in a URL's path or query value
/// percent-encoded; what is encoded already stays.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
            b'-' | b'.' | b'_' | b'~' | b'/' | b'%' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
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
    fn repository_files_are_read_from_their_urls() {
        let file = |rest: &str| {
            Some(RepoFile {
                owner: "acme".into(),
                repo: "app".into(),
                rev_and_path: rest.into(),
            })
        };
        for url in [
            "https://github.com/acme/app/blob/main/a.png?raw=true",
            "https://github.com/acme/app/raw/main/a.png",
            "https://raw.githubusercontent.com/acme/app/main/a.png?token=x",
        ] {
            assert_eq!(RepoFile::parse(url), file("main/a.png"), "{url}");
        }
        assert_eq!(
            RepoFile::parse("https://github.com/acme/app/raw/main/a&b/一%20.png"),
            file("main/a%26b/%E4%B8%80%20.png")
        );
        for url in [
            "https://github.com/user-attachments/assets/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
            "https://github.com/acme/app/raw/main",
            "https://github.com/acme/app/raw/main/../../x.png",
            "https://github.com/acme/app/raw/main/%2E%2e/x.png",
            "https://github.com/acme/app/raw/main/..%2Fx.png",
            "https://github.com.evil.example/acme/app/raw/main/a.png",
            "http://github.com/acme/app/raw/main/a.png",
        ] {
            assert_eq!(RepoFile::parse(url), None, "{url}");
        }
    }

    #[test]
    fn a_private_repository_image_is_read_through_the_api() {
        let mut server = mockito::Server::new();
        // The branch is `shots/new`, which the URL does not tell.
        let miss = server
            .mock("GET", "/repos/acme/app/contents/new/docs/a.png?ref=shots")
            .match_header("authorization", "Bearer t")
            .with_status(404)
            .with_body(r#"{"message":"Not Found"}"#)
            .create();
        let hit = server
            .mock("GET", "/repos/acme/app/contents/docs/a.png?ref=shots/new")
            .match_header("authorization", "Bearer t")
            .match_header("accept", "application/vnd.github.raw+json")
            .with_body(b"\x89PNG\xff")
            .create();
        let client = GitHubClient::new(server.url(), "t");
        assert_eq!(
            read(
                Some(&client),
                "https://github.com/acme/app/blob/shots/new/docs/a.png?raw=true"
            )
            .unwrap(),
            b"\x89PNG\xff"
        );
        miss.assert();
        hit.assert();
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
