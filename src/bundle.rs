mod response;
use crate::modules;
use base64::{Engine, engine::general_purpose::STANDARD};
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
pub(crate) const WEB_LIMIT: u64 = 256 * MIB;
const FILE_LIMIT: usize = 16_384;
const ICON_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone)]
pub(crate) struct Manifest {
    pub app: modules::WebApp,
    pub digest: String,
    pub grants: Vec<crate::ipc::Grant>,
    archive_name: String,
    icons: Vec<String>,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIcon {
    pub mime: &'static str,
    pub bytes: Arc<Vec<u8>>,
}

pub fn icon_data_uri(icon: Option<&AppIcon>) -> Option<String> {
    let icon = icon?;
    Some(format!(
        "data:{};base64,{}",
        icon.mime,
        STANDARD.encode(&*icon.bytes)
    ))
}

pub struct Bundle {
    host: String,
    assets: BundleAssets,
    icon: Option<AppIcon>,
}

enum BundleAssets {
    Memory(HashMap<String, Arc<Vec<u8>>>),
    Stored(Arc<dyn AssetSource>),
}

pub(crate) struct BundleContent {
    pub assets: HashMap<String, Arc<Vec<u8>>>,
    pub icon: Option<AppIcon>,
}

pub(crate) trait AssetSource: Send + Sync {
    fn resource(&self, path: &str, head: bool, range: &str) -> Asset;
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

fn icon_path(reference: &str) -> Option<String> {
    let name = reference.strip_prefix("./").unwrap_or(reference);
    (!name.is_empty()
        && !name.starts_with('/')
        && !name.contains([':', '?', '#'])
        && regular_path(name))
    .then(|| name.to_owned())
}

fn icon_mime(name: &str) -> Option<&'static str> {
    match mime_type(name) {
        mime @ ("image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/x-icon"
        | "image/svg+xml") => Some(mime),
        _ => None,
    }
}

fn valid_icon_data(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP",
        "image/x-icon" => bytes.len() >= 6 && bytes.starts_with(&[0, 0, 1, 0]),
        "image/svg+xml" => valid_svg_icon(bytes),
        _ => false,
    }
}

fn valid_svg_icon(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let lower = text.to_ascii_lowercase();
    if !(text.starts_with("<svg") || (text.starts_with("<?xml") && text.find("<svg").is_some()))
        || [
            "<!doctype",
            "<!entity",
            "<script",
            "<foreignobject",
            "<iframe",
            "<object",
            "<embed",
            "<style",
            "@import",
            "@font-face",
            "xml:base",
        ]
        .iter()
        .any(|token| lower.contains(token))
    {
        return false;
    }
    for attribute in ["href", "src"] {
        let mut remaining = lower.as_str();
        while let Some(index) = remaining.find(attribute) {
            let suffix = &remaining[index + attribute.len()..];
            let value = suffix.trim_start();
            if let Some(value) = value.strip_prefix('=') {
                if attribute == "src" {
                    return false;
                }
                let value = value.trim_start();
                let Some(quote) = value.chars().next() else {
                    return false;
                };
                let value = if matches!(quote, '\'' | '"') {
                    &value[quote.len_utf8()..]
                } else {
                    value
                };
                if !value.starts_with('#') {
                    return false;
                }
            }
            remaining = suffix;
        }
    }
    let mut remaining = lower.as_str();
    while let Some(index) = remaining.find("url") {
        let suffix = &remaining[index + 3..];
        let function = suffix.trim_start();
        if let Some(value) = function.strip_prefix('(')
            && !value.trim_start().starts_with('#')
        {
            return false;
        }
        remaining = suffix;
    }
    true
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
        let icons = metadata["icons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|icon| {
                icon.as_str()
                    .or_else(|| icon.get("src").and_then(Value::as_str))
                    .and_then(icon_path)
            })
            .collect();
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
            grants: crate::ipc::grants(&metadata)?,
            archive_name: archive,
            icons,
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
        let assets = read_assets(archive)?;
        let icon = self.icons.iter().find_map(|path| {
            let mime = icon_mime(path)?;
            let bytes = assets.get(path)?;
            (bytes.len() <= ICON_LIMIT && valid_icon_data(mime, bytes)).then(|| AppIcon {
                mime,
                bytes: Arc::clone(bytes),
            })
        });
        Ok(Bundle {
            host: format!("www.{}", self.app.id),
            assets: BundleAssets::Memory(assets),
            icon,
        })
    }
}

impl Bundle {
    pub(crate) fn stored(
        host: String,
        icon: Option<AppIcon>,
        assets: Arc<dyn AssetSource>,
    ) -> Self {
        Self {
            host,
            assets: BundleAssets::Stored(assets),
            icon,
        }
    }

    pub(crate) fn take_assets(self) -> Option<BundleContent> {
        match self.assets {
            BundleAssets::Memory(assets) => Some(BundleContent {
                assets,
                icon: self.icon,
            }),
            BundleAssets::Stored(_) => None,
        }
    }

    pub fn icon(&self) -> Option<&AppIcon> {
        self.icon.as_ref()
    }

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
        match &self.assets {
            BundleAssets::Memory(assets) => assets.get(&path).map_or_else(
                || error(404),
                |bytes| Asset::public(mime_type(&path), Arc::clone(bytes), method == "HEAD", range),
            ),
            BundleAssets::Stored(source) => source.resource(&path, method == "HEAD", range),
        }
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

pub(crate) fn mime_type(name: &str) -> &'static str {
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
        for bad in [
            "",
            "/icon.svg",
            "../icon.svg",
            "icons/../icon.svg",
            "https://example.org/icon.svg",
            "icon.svg?size=64",
            "icon.svg#mark",
            "C:icon.svg",
            "icons\\icon.svg",
        ] {
            assert!(icon_path(bad).is_none(), "{bad}");
        }
        assert_eq!(
            icon_path("./icons/app.svg").as_deref(),
            Some("icons/app.svg")
        );
        assert_eq!(icon_mime("app.png"), Some("image/png"));
        assert_eq!(icon_mime("app.txt"), None);
    }

    #[test]
    fn resolves_the_first_valid_packaged_icon_and_encodes_it_for_the_host() {
        use std::io::Write;

        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (path, bytes) in [
            ("usr/www/index.html", b"<title>App</title>".as_slice()),
            ("usr/www/invalid.svg", b"<script/>".as_slice()),
            (
                "usr/www/icon.svg",
                b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
            ),
            ("usr/www/ignored.txt", b"plain text"),
        ] {
            zip.start_file(path, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        let archive = zip.finish().unwrap().into_inner();
        let metadata = serde_json::json!({
            "id": "icons.test.dweb",
            "name": "Icon test",
            "version": "1.0",
            "bundle_url": "./app.zip",
            "bundle_size": archive.len(),
            "bundle_hash": format!("sha256:{:x}", Sha256::digest(&archive)),
            "icons": [
                "https://example.org/icon.svg",
                "../icon.svg",
                "missing.png",
                "invalid.svg",
                {"src": "ignored.txt", "type": "text/plain"},
                {"src": "./icon.svg", "type": "image/svg+xml"}
            ]
        });
        let manifest = Manifest::parse(metadata.to_string().as_bytes()).unwrap();
        let bundle = manifest.verify(&archive).unwrap();
        let icon = bundle.icon().unwrap();
        assert_eq!(icon.mime, "image/svg+xml");
        assert_eq!(
            icon.bytes.as_slice(),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"
        );
        assert_eq!(
            icon_data_uri(Some(icon)).unwrap(),
            format!(
                "data:image/svg+xml;base64,{}",
                STANDARD.encode(&*icon.bytes)
            )
        );
    }

    #[test]
    fn ignores_invalid_and_oversized_icon_payloads() {
        assert!(!valid_icon_data("image/png", b"not a png"));
        assert!(!valid_icon_data("image/svg+xml", b"<html></html>"));
        assert!(!valid_icon_data(
            "image/svg+xml",
            b"<svg><image href=\"https://example.org/icon.png\"/></svg>"
        ));
        assert!(!valid_icon_data(
            "image/svg+xml",
            b"<svg><script>alert(1)</script></svg>"
        ));
        assert!(!valid_icon_data(
            "image/svg+xml",
            b"<svg><path style=\"fill:url(https://example.org/a.png)\"/></svg>"
        ));
        assert!(valid_icon_data(
            "image/svg+xml",
            b"<?xml version=\"1.0\"?><svg/>"
        ));
        assert!(valid_icon_data(
            "image/svg+xml",
            b"<svg><defs><linearGradient id=\"g\"/></defs><path fill=\"url(#g)\"/></svg>"
        ));
        assert!(ICON_LIMIT < WEB_LIMIT as usize);
        assert!(icon_data_uri(None).is_none());
    }

    #[test]
    fn scopes_url_decoding_and_binary_content() {
        let b = Bundle {
            host: "www.a.dweb".into(),
            assets: BundleAssets::Memory(HashMap::from([
                ("index.html".into(), Arc::new(b"main".to_vec())),
                ("子/a b.wasm".into(), Arc::new(vec![0, 42, 255])),
            ])),
            icon: None,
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
