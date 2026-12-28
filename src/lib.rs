pub mod apps;
pub mod browser_link;
pub mod bundle;
pub mod engine;
pub mod ipc;
pub mod javascript;
pub mod library;
pub mod message;
pub mod modules;
pub mod motion;
pub mod navigation;
pub mod profile;
pub mod taskbar;
pub mod ui;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[path = "windows.rs"]
pub mod windows;
use browser_link::Target;
use modules::Link;
use profile::ProfileName;

use std::path::PathBuf;

pub const MAC_CEF_API_HASH: &[u8] = b"e01e9208f887490aa249d57f56761ab9c0c3f7ac";
pub const WINDOWS_CEF_API_HASH: &[u8] = b"8f211699a44daedd96ae2a89bbf3a8f2abc229f3";
pub const SMOKE_TITLE: &str = "jixo-renderer-ready";

pub struct LaunchOptions {
    pub url: String,
    pub data_dir: PathBuf,
    pub apps: apps::Catalog,
    pub selected_app: Option<String>,
    pub management: Option<apps::Management>,
    fixture_store: Option<PathBuf>,
    pub ipc_test: bool,
    pub windows_test: bool,
    pub benchmark_windows: bool,
    pub bundle_test: bool,
    pub manager_test: Option<PathBuf>,
    pub native_picker_test: bool,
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
        let mut url = modules::DESKTOP.to_owned();
        let mut profile = ProfileName::default();
        let mut profiles_test = false;
        let mut routes_test = false;
        let mut modules_test = false;
        let mut initial_link = None;
        let mut manifest = None;
        let mut management = None;
        let mut selected_app = None;
        let mut fixture_store = None;
        let mut has_url = false;
        let mut bundle_test = false;
        let mut ipc_test = false;
        let mut windows_test = false;
        let mut benchmark_windows = false;
        let mut manager_test = None;
        let mut native_picker_test = false;
        let mut javascript_test = false;
        let mut benchmark_tabs = None;
        let mut navigation_test = false;
        let mut data_dir = None;
        let mut smoke = false;
        for arg in args {
            if let Some(value) = arg.strip_prefix("--url=") {
                if has_url {
                    return Err("Choose only one launch URL.".into());
                }
                has_url = true;
                initial_link = Link::launch(value);
                url = if matches!(initial_link, Some(Link::OpenApp(_))) {
                    modules::DESKTOP.to_owned()
                } else if let Some(link) = &initial_link {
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
            } else if let Some(cmd) = apps::Management::parse(&arg) {
                if management.replace(cmd).is_some() {
                    return Err("Choose one application management command.".into());
                }
            } else if let Some(id) = arg.strip_prefix("--open-app=") {
                if !bundle::valid_id(id) || selected_app.replace(id.to_owned()).is_some() {
                    return Err("Choose one valid installed application ID.".into());
                }
            } else if let Some(directory) = arg
                .strip_prefix("--installed-bundle-test=")
                .or_else(|| arg.strip_prefix("--ipc-test="))
                .or_else(|| arg.strip_prefix("--windows-test="))
                .or_else(|| arg.strip_prefix("--benchmark-windows="))
            {
                let directory = PathBuf::from(directory);
                if !directory.is_absolute() || fixture_store.replace(directory).is_some() {
                    return Err("Expected an absolute fixture catalogue directory.".into());
                }
                benchmark_windows = arg.starts_with("--benchmark-windows=");
                windows_test = benchmark_windows || arg.starts_with("--windows-test=");
                ipc_test = arg.starts_with("--ipc-test=");
                bundle_test = !windows_test && !ipc_test;
                smoke = true;
            } else if let Some(path) = arg.strip_prefix("--app-manifest=") {
                if manifest.is_some() {
                    return Err("Choose one local bundle per launch.".into());
                }
                manifest = Some(PathBuf::from(path));
            } else if let Some(path) = arg
                .strip_prefix("--manager-test=")
                .or_else(|| arg.strip_prefix("--native-manager-test="))
            {
                native_picker_test = arg.starts_with("--native-manager-test=");
                let directory = PathBuf::from(path);
                if !directory.is_absolute()
                    || (native_picker_test
                        && !directory
                            .file_name()
                            .and_then(|p| p.to_str())
                            .is_some_and(|n| n.starts_with("jixo-native-")))
                    || manager_test.replace(directory).is_some()
                {
                    return Err("Expected a single manager fixture directory.".into());
                }
                smoke = true;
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
            ipc_test,
            windows_test,
            manager_test.is_some(),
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
        if management.is_some()
            && (has_url || smoke || manifest.is_some() || selected_app.is_some())
        {
            return Err("Application management cannot be combined with a browser launch.".into());
        }
        if (manifest.is_some() && selected_app.is_some())
            || (bundle_test
                && (manifest.is_some() == fixture_store.is_some()
                    || fixture_store.is_some() != selected_app.is_some()))
            || (!bundle_test
                && (manifest.is_some() || selected_app.is_some())
                && (smoke || has_url))
        {
            return Err("Choose one app launch mode or its matching dedicated bundle test.".into());
        }
        if let Some(Link::OpenApp(id)) = &initial_link {
            selected_app = Some(id.clone());
        }
        let mut apps = apps::Catalog::new();
        if let Some(path) = manifest {
            let preview = apps::Entry::preview(&path)?;
            selected_app = Some(preview.app().id.clone());
            apps.insert(preview.app().id.clone(), preview);
        }
        let data_dir = match data_dir {
            Some(path) => path,
            None => default_data_dir()?,
        };
        Ok(Self {
            url,
            data_dir,
            apps,
            selected_app,
            management,
            fixture_store,
            ipc_test,
            benchmark_windows,
            windows_test,
            manager_test,
            native_picker_test,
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

    pub fn start_url(&self) -> &str {
        if self.windows_test {
            modules::DESKTOP
        } else {
            &self.url
        }
    }

    pub fn catalog_dir(&self) -> PathBuf {
        self.profile
            .library_dir(&self.data_dir)
            .expect("launch profile is persistent")
    }

    pub fn discover_apps(&mut self) -> Result<(), String> {
        let directory = self
            .fixture_store
            .clone()
            .unwrap_or_else(|| self.catalog_dir());
        let installed = apps::discover(&directory)?;
        for (id, entry) in installed {
            if self.apps.insert(id, entry).is_some() {
                return Err("This application is installed. Use --open-app or choose a separate preview profile.".into());
            }
        }
        if self
            .selected_app
            .as_ref()
            .is_some_and(|id| !self.apps.contains_key(id))
        {
            return Err("Application is not installed in this profile.".into());
        }
        Ok(())
    }
}

fn default_data_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .ok_or("LOCALAPPDATA is not set.")?;
        Ok(PathBuf::from(base).join("Jixo Browser"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(
            PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set.")?)
                .join("Library/Application Support/Jixo Browser"),
        )
    }
}

extern crate self as jixo_browser;

#[cfg(test)]
mod tests {
    use super::*;

    fn test_path(name: &str) -> String {
        std::env::temp_dir()
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn ordinary_launch_starts_on_desk_and_urls_stay_direct() {
        for args in [
            vec![],
            vec!["--profile=工作"],
            vec!["--open-app=notes.demo.dweb"],
            vec!["--url=dweb://open?app_id=desk.browser.dweb"],
        ] {
            assert_eq!(
                LaunchOptions::parse(args.into_iter().map(String::from))
                    .unwrap()
                    .start_url(),
                modules::DESKTOP
            );
        }
        assert_eq!(
            LaunchOptions::parse(["--url=https://example.org/".into()])
                .unwrap()
                .start_url(),
            "https://example.org/"
        );
    }

    #[test]
    fn window_fixture_requires_one_loopback_run_and_a_catalogue() {
        let data_dir = test_path("jixo-windows-data");
        let catalogue = test_path("jixo-windows-catalogue");
        let windows_test = format!("--windows-test={catalogue}");
        let benchmark_test = format!("--benchmark-windows={catalogue}");
        let parse = |mode: &str, extra: &str| {
            LaunchOptions::parse([
                format!("--data-dir={data_dir}"),
                "--url=http://127.0.0.1:4281/".into(),
                mode.into(),
                extra.into(),
            ])
        };
        let valid = parse(&windows_test, "--profile=window").unwrap();
        assert!(
            valid.windows_test && valid.smoke && !valid.bundle_test && !valid.benchmark_windows
        );
        let timed = parse(&benchmark_test, "--profile=window").unwrap();
        assert!(timed.windows_test && timed.smoke && timed.benchmark_windows);
        assert!(parse(&benchmark_test, "--benchmark-tabs=1").is_err());
        assert!(LaunchOptions::parse([benchmark_test]).is_err());
        assert!(parse("--windows-test=relative", "--profile=window").is_err());
        assert!(parse(&windows_test, "--open-app=demo.dweb").is_err());
        assert!(parse(&windows_test, "--navigation-test").is_err());
    }

    #[test]
    fn restricts_benchmark_to_bounded_fresh_loopback_runs() {
        let data_dir = test_path("jixo-benchmark");
        let parse = |count: &str, address: &str| {
            LaunchOptions::parse([
                format!("--benchmark-tabs={count}"),
                format!("--url={address}"),
                format!("--data-dir={data_dir}"),
            ])
        };
        assert!(parse("10", "https://example.org/").is_err());
        assert!(parse("99", "http://127.0.0.1:4343/").is_err());
        let options = parse("5", "http://127.0.0.1:4343/").unwrap();
        assert!(options.smoke);
        assert_eq!(options.benchmark_tabs, Some(5));
    }

    #[test]
    fn separates_store_operations_from_launch_and_fixture_modes() {
        for args in [
            vec!["--list-apps", "--uninstall-app=demo.dweb"],
            vec!["--open-app=demo.dweb", "--install-manifest=a"],
            vec!["--update-manifest=a", "--url=https://example.org"],
            vec!["--open-app=web.browser.dweb"],
        ] {
            assert!(LaunchOptions::parse(args.into_iter().map(String::from)).is_err());
        }
        assert!(
            LaunchOptions::parse([
                "--open-app=demo.dweb".into(),
                "--bundle-test".into(),
                "--url=http://127.0.0.1:80/".into(),
                format!("--data-dir={}", test_path("jixo-bundle")),
            ])
            .is_err()
        );
        assert!(
            LaunchOptions::parse([
                format!("--installed-bundle-test={}", test_path("jixo-installed")),
                "--open-app=demo.dweb".into(),
            ])
            .is_err()
        );
    }

    #[test]
    fn requires_a_registered_app_for_launch_links() {
        let mut options = LaunchOptions::parse([
            "--url=dweb://open?app_id=local.demo.dweb".into(),
            format!(
                "--data-dir={}",
                std::env::temp_dir()
                    .join(format!("jixo-empty-{}", getrandom::u64().unwrap()))
                    .display()
            ),
        ])
        .unwrap();
        assert_eq!(options.selected_app.as_deref(), Some("local.demo.dweb"));
        assert!(
            options
                .discover_apps()
                .unwrap_err()
                .contains("not installed")
        );
    }

    #[test]
    fn keeps_native_selection_in_the_isolated_manager_flow() {
        let data_dir = test_path("jixo-check");
        let other = test_path("other");
        let native = test_path("jixo-native-test");
        let parse = |path: &str| {
            LaunchOptions::parse([
                format!("--native-manager-test={path}"),
                "--url=http://127.0.0.1:22123/".into(),
                format!("--data-dir={data_dir}"),
            ])
        };
        assert!(parse(&other).is_err());
        assert!(parse("jixo-native-relative").is_err());
        let options = parse(&native).unwrap();
        assert!(options.smoke && options.native_picker_test && options.manager_test.is_some());
        assert!(LaunchOptions::parse([format!("--native-manager-test={native}")]).is_err());
    }

    #[test]
    fn rejects_direct_cef_switches() {
        assert!(LaunchOptions::parse(["--no-sandbox".into()]).is_err());
    }

    #[test]
    fn requires_isolated_loopback_fixture_for_smoke_mode() {
        assert!(LaunchOptions::parse(["--smoke-test".into()]).is_err());
        let data_dir = format!("--data-dir={}", test_path("jixo-smoke"));
        let options = LaunchOptions::parse([
            "--smoke-test".into(),
            "--url=http://127.0.0.1:54700/".into(),
            data_dir.clone(),
        ])
        .unwrap();
        assert!(options.smoke);
        assert!(
            LaunchOptions::parse([
                "--smoke-test".into(),
                "--url=http://127.0.0.1:80@example.org/".into(),
                data_dir,
            ])
            .is_err()
        );
    }
}
