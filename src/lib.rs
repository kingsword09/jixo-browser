pub mod browser_link;
pub mod bundle;
pub mod javascript;
pub mod library;
pub mod message;
pub mod modules;
pub mod navigation;
pub mod profile;
use browser_link::Target;
use modules::Link;
use profile::ProfileName;

use std::{path::PathBuf, sync::Arc};

pub const MAC_CEF_API_HASH: &[u8] = b"e01e9208f887490aa249d57f56761ab9c0c3f7ac";
pub const SMOKE_TITLE: &str = "fde2e-renderer-ready";

pub struct LaunchOptions {
    pub url: String,
    pub data_dir: PathBuf,
    pub bundle: Option<Arc<bundle::Bundle>>,
    pub bundle_test: bool,
    pub initial_link: Option<Link>,
    pub routes_test: bool,
    pub modules_test: bool,
    pub smoke: bool,
    pub navigation_test: bool,
    pub profiles_test: bool,
    pub javascript_test: bool,
    pub benchmark_tabs: Option<u8>,
    pub profile: ProfileName,
}

impl LaunchOptions {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut url = navigation::HOME.to_owned();
        let mut profile = ProfileName::default();
        let mut profiles_test = false;
        let mut routes_test = false;
        let mut modules_test = false;
        let mut initial_link = None;
        let mut manifest = None;
        let mut bundle_test = false;
        let mut javascript_test = false;
        let mut benchmark_tabs = None;
        let mut navigation_test = false;
        let mut data_dir = None;
        let mut smoke = false;
        for arg in args {
            if let Some(value) = arg.strip_prefix("--url=") {
                initial_link = Link::parse(value);
                url = if let Some(link) = &initial_link {
                    if link.target() == Target::System {
                        return Err("System-browser handoff requires an interactive link.".into());
                    }
                    link.destination(library::PROVIDERS[0])
                        .ok_or("Invalid browser link.")?
                } else if matches!(url::Url::parse(value), Ok(url) if matches!(url.scheme(), "http" | "https") && url.has_host())
                {
                    value.into()
                } else {
                    return Err("Expected HTTP, HTTPS or a browser DWeb link.".into());
                };
            } else if let Some(value) = arg.strip_prefix("--data-dir=") {
                let path = PathBuf::from(value);
                if !path.is_absolute() {
                    return Err("The data directory must be an absolute path.".into());
                }
                data_dir = Some(path);
            } else if let Some(name) = arg.strip_prefix("--profile=") {
                profile = ProfileName::browser(name).ok_or("The profile needs a name.")?;
            } else if let Some(count) = arg.strip_prefix("--benchmark-tabs=") {
                benchmark_tabs = match count {
                    "1" => Some(1),
                    "5" => Some(5),
                    "10" => Some(10),
                    _ => return Err("The benchmark requires 1, 5 or 10 tabs.".into()),
                };
                smoke = true;
            } else if let Some(path) = arg.strip_prefix("--app-manifest=") {
                if manifest.is_some() {
                    return Err("Choose one local bundle per launch.".into());
                }
                manifest = Some(PathBuf::from(path));
            } else if arg == "--bundle-test" {
                bundle_test = true;
                smoke = true;
            } else if arg == "--modules-test" {
                modules_test = true;
                smoke = true;
            } else if arg == "--routes-test" {
                routes_test = true;
                smoke = true;
            } else if arg == "--javascript-test" {
                javascript_test = true;
                smoke = true;
            } else if arg == "--profiles-test" {
                profiles_test = true;
                smoke = true;
            } else if arg == "--navigation-test" {
                navigation_test = true;
                smoke = true;
            } else if arg == "--smoke-test" {
                smoke = true;
            } else {
                return Err(format!("Unknown argument {arg}"));
            }
        }
        if [
            bundle_test,
            modules_test,
            routes_test,
            profiles_test,
            navigation_test,
            javascript_test,
            benchmark_tabs.is_some(),
        ]
        .into_iter()
        .filter(|enabled| *enabled)
        .count()
            > 1
        {
            return Err("Run one acceptance flow at a time.".into());
        }
        let local_fixture = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(port, _)| port.parse::<std::num::NonZeroU16>().ok())
            .is_some();
        if smoke && (!local_fixture || data_dir.is_none()) {
            return Err(
                "The smoke test needs a loopback URL and a separate data directory.".into(),
            );
        }
        if (bundle_test && manifest.is_none())
            || (manifest.is_some() && !bundle_test && (smoke || url != navigation::HOME))
        {
            return Err("Use --app-manifest by itself or with the dedicated bundle test.".into());
        }
        let bundle = manifest
            .as_deref()
            .map(bundle::Bundle::load)
            .transpose()?
            .map(Arc::new);
        let data_dir = match data_dir {
            Some(path) => path,
            None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set.")?)
                .join("Library/Application Support/Fde2e Browser"),
        };
        Ok(Self {
            url,
            data_dir,
            bundle,
            bundle_test,
            initial_link,
            modules_test,
            routes_test,
            smoke,
            navigation_test,
            profiles_test,
            javascript_test,
            benchmark_tabs,
            profile,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricts_benchmark_to_bounded_fresh_loopback_runs() {
        let parse = |count: &str, address: &str| {
            LaunchOptions::parse([
                format!("--benchmark-tabs={count}"),
                format!("--url={address}"),
                "--data-dir=/tmp/fde2e-benchmark".into(),
            ])
        };
        assert!(parse("10", "https://example.org/").is_err());
        assert!(parse("99", "http://127.0.0.1:4343/").is_err());
        let options = parse("5", "http://127.0.0.1:4343/").unwrap();
        assert!(options.smoke);
        assert_eq!(options.benchmark_tabs, Some(5));
    }

    #[test]
    fn rejects_direct_cef_switches() {
        assert!(LaunchOptions::parse(["--no-sandbox".into()]).is_err());
    }

    #[test]
    fn requires_isolated_loopback_fixture_for_smoke_mode() {
        assert!(LaunchOptions::parse(["--smoke-test".into()]).is_err());
        let options = LaunchOptions::parse([
            "--smoke-test".into(),
            "--url=http://127.0.0.1:54700/".into(),
            "--data-dir=/tmp/fde2e-smoke".into(),
        ])
        .unwrap();
        assert!(options.smoke);
        assert!(
            LaunchOptions::parse([
                "--smoke-test".into(),
                "--url=http://127.0.0.1:80@example.org/".into(),
                "--data-dir=/tmp/fde2e-smoke".into(),
            ])
            .is_err()
        );
    }
}
