//! Read the static frontend in a PLAOC/JMM distribution. No archive entry is
//! extracted to disk and the server program is never served as a web asset.
mod response;
use crate::modules;
use percent_encoding::percent_decode_str;
pub use response::Asset;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{Cursor, Read},
    path::{Component, Path},
    sync::Arc,
};
use url::Url;
use zip::ZipArchive;

pub(crate) const MIB: u64 = 1024 * 1024;
pub(crate) const ARCHIVE_LIMIT: u64 = 128 * MIB;
const WEB_LIMIT: u64 = 256 * MIB;
const FILE_LIMIT: usize = 16_384;

#[derive(Clone)]
pub(crate) struct Manifest {
    pub app: modules::WebApp,
    pub digest: String,
    archive_name: String,
    pub size: u64,
}

pub struct Bundle {
    host: String,
    assets: HashMap<String, Arc<Vec<u8>>>,
}

fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > limit {
        return Err("Expected a regular file within the bundle size limit.".into());
    }
    let file = File::open(path).map_err(|e| format!("Cannot open bundle file: {e}"))?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("Bundle input too large".into());
    }
    Ok(bytes)
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.ends_with(".dweb")
        && id.len() <= 249
        && modules::query(id).is_none()
        && id.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn archive_path(reference: &str) -> Result<String, String> {
    let name = reference.strip_prefix("./").unwrap_or(reference);
    let mut parts = Path::new(name).components();
    if !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
        || name.contains(['/', '\\', ':', '?', '#', '\0'])
        || !name.ends_with(".zip")
    {
        return Err("bundle_url must name a neighboring ZIP file.".into());
    }
    Ok(name.into())
}

fn regular_path(name: &str) -> bool {
    !name.contains(['\\', '\0'])
        && !name.chars().any(char::is_control)
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

impl Manifest {
    pub(crate) fn read(path: &Path) -> Result<(Self, Vec<u8>, Vec<u8>), String> {
        let metadata = read_file(path, MIB)?;
        let info = Self::parse(&metadata)?;
        let zip = read_file(&path.with_file_name(&info.archive_name), ARCHIVE_LIMIT)?;
        Ok((info, metadata, zip))
    }

    pub(crate) fn parse(metadata: &[u8]) -> Result<Self, String> {
        let metadata: Value =
            serde_json::from_slice(metadata).map_err(|e| format!("Invalid PLAOC metadata: {e}"))?;
        let field = |key: &str| {
            metadata[key]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| format!("Missing manifest field {key}"))
        };
        let id = field("id")?;
        if !valid_id(id) {
            return Err("Invalid or reserved .dweb application ID".into());
        }
        let name = field("name")?.to_owned();
        let version = field("version")?.to_owned();
        let short_name = metadata["short_name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&name)
            .to_owned();
        let archive = archive_path(field("bundle_url")?)?;
        let size = metadata["bundle_size"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= ARCHIVE_LIMIT)
            .ok_or("Invalid bundle_size")?;
        let digest = field("bundle_hash")?
            .strip_prefix("sha256:")
            .filter(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
            .ok_or("Invalid PLAOC bundle_hash")?
            .to_owned();
        Ok(Self {
            app: modules::WebApp {
                id: id.into(),
                name,
                short_name,
                version,
            },
            digest,
            archive_name: archive,
            size,
        })
    }

    pub(crate) fn verify(&self, archive: &[u8]) -> Result<Bundle, String> {
        if archive.len() as u64 != self.size {
            return Err("PLAOC bundle_size mismatch".into());
        }
        if self.digest != format!("{:x}", Sha256::digest(archive)) {
            return Err("PLAOC bundle_hash mismatch".into());
        }
        Ok(Bundle {
            host: format!("www.{}", self.app.id),
            assets: read_assets(archive)?,
        })
    }
}

impl Bundle {
    pub fn resource(&self, method: &str, raw: &str) -> Asset {
        self.ranged_resource(method, raw, "")
    }

    fn owns_url(&self, url: &Url) -> bool {
        url.scheme() == "https"
            && url.host_str() == Some(&self.host)
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    }

    pub fn owns_origin(&self, raw: &str) -> bool {
        Url::parse(raw).is_ok_and(|url| self.owns_url(&url))
    }

    pub fn ranged_resource(&self, method: &str, raw: &str, range: &str) -> Asset {
        let error = |status| Asset::document(status, "text/plain", Vec::new());
        if !matches!(method, "GET" | "HEAD") {
            return error(405);
        }
        let Ok(url) = Url::parse(raw) else {
            return error(400);
        };
        if !self.owns_url(&url) {
            return error(404);
        }
        let mut path = String::new();
        for component in url.path().trim_start_matches('/').split('/') {
            if component.is_empty() {
                continue;
            }
            let Ok(name) = percent_decode_str(component).decode_utf8() else {
                return error(400);
            };
            if name.contains('/') || !regular_path(&name) {
                return error(400);
            }
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(&name);
        }
        if url.path().ends_with('/') {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str("index.html");
        }
        let Some(bytes) = self.assets.get(&path) else {
            return error(404);
        };
        Asset::public(mime_type(&path), Arc::clone(bytes), method == "HEAD", range)
    }
}

fn read_assets(archive: &[u8]) -> Result<HashMap<String, Arc<Vec<u8>>>, String> {
    let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(|e| format!("Invalid ZIP: {e}"))?;
    if zip.len() > FILE_LIMIT {
        return Err("Too many ZIP entries".into());
    }
    let mut remaining = WEB_LIMIT;
    let mut assets = HashMap::new();
    for i in 0..zip.len() {
        let file = zip
            .by_index(i)
            .map_err(|e| format!("Invalid ZIP entry: {e}"))?;
        let name = file.name().map_err(|e| format!("Invalid ZIP path: {e}"))?;
        let name = name.as_ref();
        if file.is_symlink()
            || file.enclosed_name().is_none()
            || !regular_path(name.strip_suffix('/').unwrap_or(name))
        {
            return Err("Unsafe ZIP entry".into());
        }
        if file.is_dir() {
            continue;
        }
        let Some(path) = name.strip_prefix("usr/www/").map(str::to_owned) else {
            continue;
        };
        let expected = file.size();
        if expected > remaining {
            return Err("Expanded bundle exceeds web asset limit".into());
        }
        let mut bytes = Vec::new();
        file.take(expected + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Invalid ZIP data: {e}"))?;
        if bytes.len() as u64 != expected {
            return Err("Invalid expanded ZIP length".into());
        }
        remaining -= expected;
        if assets.insert(path, Arc::new(bytes)).is_some() {
            return Err("Duplicate web asset".into());
        }
    }
    if !assets.contains_key("index.html") {
        return Err("Missing usr/www/index.html".into());
    }
    Ok(assets)
}

fn mime_type(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "txt" => "text/plain",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricts_names_and_bundle_locations() {
        for id in [
            "bad",
            "a..dweb",
            "EX.dweb",
            "web.browser.dweb",
            "dns.std.dweb",
            "-a.dweb",
            "a.dweb/",
            "a:443.dweb",
        ] {
            assert!(!valid_id(id), "{id}");
        }
        assert!(valid_id("app.example.com.dweb"));
        assert_eq!(archive_path("./a.zip").unwrap(), "a.zip");
        for raw in [
            "../x.zip",
            "https://example.org/a.zip",
            "/a.zip",
            "a/b.zip",
            "a.zip?x",
            "a\\b.zip",
            "",
        ] {
            assert!(archive_path(raw).is_err(), "{raw}");
        }
        for bad in [
            "/a",
            "../usr/www/a",
            "usr/www/../server/a",
            "usr/www/a\\b",
            "usr//www/index.html",
        ] {
            assert!(!regular_path(bad), "{bad}");
        }
    }

    #[test]
    fn scopes_url_decoding_and_binary_content() {
        let b = Bundle {
            host: "www.a.dweb".into(),
            assets: HashMap::from([
                ("index.html".into(), Arc::new(b"main".to_vec())),
                ("子/a b.wasm".into(), Arc::new(vec![0, 42, 255])),
            ]),
        };
        let get = |path: &str| b.resource("GET", &format!("https://www.a.dweb/{path}"));
        assert_eq!(get("?version=2").body(), b"main");
        let wasm = get("%E5%AD%90/a%20b.wasm?v=3");
        assert_eq!(wasm.mime, "application/wasm");
        assert_eq!(wasm.body(), [0, 42, 255]);
        assert_eq!(get("a%2fb").status, 400);
        assert_eq!(get("usr/server/index.js").status, 404);
        assert_eq!(b.resource("POST", "https://www.a.dweb/").status, 405);
        assert_eq!(b.resource("GET", "https://www.a.dweb:81/").status, 404);
        assert_eq!(b.resource("GET", "https://www.b.dweb/").status, 404);
        assert!(b.owns_origin("https://www.a.dweb:443/index.html"));
        for url in [
            "http://www.a.dweb/",
            "https://www.a.dweb.example/",
            "https://www.a.dweb:444/index.html",
            "https://guest@www.a.dweb/",
            "https://www.a.dweb@www.b.dweb/",
        ] {
            assert!(!b.owns_origin(url));
            assert_eq!(b.ranged_resource("GET", url, "bytes=0-1").status, 404);
        }
        assert_eq!(
            b.ranged_resource("GET", "https://www.a.dweb/usr/server/index.js", "bytes=0-1")
                .status,
            404
        );
    }
}
