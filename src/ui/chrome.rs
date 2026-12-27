use super::model::{CMD_CHROME_ACTION, CMD_CHROME_LAYOUT, ChromeSnapshot, ShellHostMode};
use base64::Engine;
use nsh_core::access::Capabilities;
use serde::Serialize;
use serde_json::json;

const BROWSER_ICON: &str = include_str!("../../assets/browser-icons/web.browser.dweb.svg");
const MANAGER_ICON: &str = include_str!("../../assets/browser-icons/jmm.browser.dweb.svg");

pub fn built_in_titlebar_icon(key: &str) -> Option<&'static str> {
    match key {
        crate::modules::BROWSER => Some(BROWSER_ICON),
        crate::modules::JMM => Some(MANAGER_ICON),
        _ => None,
    }
}

#[derive(Clone, Debug, Serialize)]
struct ShellRootConfig {
    snapshot: ChromeSnapshot,
    windows_desktop: bool,
    title: String,
    preferred_size: (i32, i32),
}

pub fn chrome_registry() -> nsh_core::element::Registry {
    use nsh_base::parts;
    nsh_base::registry_of([
        parts::core as parts::Part,
        parts::overlays,
        parts::text_view,
    ])
}

pub fn shell_root(channel: &nsh_engine::HostChannel, initial: ChromeSnapshot) -> nsh_engine::App {
    shell_root_with_mode(
        channel,
        initial,
        ShellHostMode::Embedded,
        "Jixo Browser",
        (1100, 740),
        None,
    )
}

pub fn shell_root_with_mode(
    channel: &nsh_engine::HostChannel,
    initial: ChromeSnapshot,
    host_mode: ShellHostMode,
    title: impl Into<String>,
    preferred_size: (i32, i32),
    icon: Option<&crate::bundle::AppIcon>,
) -> nsh_engine::App {
    let config = ShellRootConfig {
        snapshot: initial,
        windows_desktop: host_mode == ShellHostMode::WindowsDesktopWindow,
        title: title.into(),
        preferred_size,
    };
    let mut capabilities = Capabilities::default();
    capabilities.host = vec![CMD_CHROME_ACTION.to_owned(), CMD_CHROME_LAYOUT.to_owned()];
    capabilities.windows = config.windows_desktop.then(Default::default);
    capabilities.application = config.windows_desktop;
    let serde_json::Value::Object(mut params) = json!(config) else {
        unreachable!()
    };
    if config.windows_desktop {
        let icon = crate::bundle::icon_data_uri(icon).or_else(|| {
            built_in_titlebar_icon(&config.snapshot.surface_key).map(|svg| {
                format!(
                    "data:image/svg+xml;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(svg)
                )
            })
        });
        if let Some(icon) = icon {
            params.insert("icon".into(), json!(icon));
        }
    }
    channel.set_params(params);
    let mut bundle =
        nsh_engine::Bundle::source(include_str!("../../assets/solid-glass/chrome.js").to_owned());
    bundle.policy.declared = Some(capabilities);
    nsh_engine::App::Js(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titlebar_artwork_matches_the_desktop_launcher() {
        let mut registry = crate::modules::Registry::default();
        registry.enable_desktop();
        for (key, path) in [
            (crate::modules::BROWSER, "browser.svg"),
            (crate::modules::JMM, "manager.svg"),
        ] {
            let url = format!("{}{path}", crate::modules::DESKTOP);
            let response = registry.respond("GET", &url);
            assert_eq!(response.status, 200);
            assert_eq!(built_in_titlebar_icon(key), Some(response.body.as_str()));
        }
        assert_eq!(built_in_titlebar_icon(crate::modules::DESK), None);
        assert_eq!(built_in_titlebar_icon("alpha.demo.dweb"), None);
    }

    #[test]
    fn glass_desktop_grants_and_built_in_icons_are_host_owned() {
        for key in [
            crate::modules::BROWSER,
            crate::modules::JMM,
            "alpha.demo.dweb",
        ] {
            let channel = nsh_engine::HostChannel::new();
            let config = ShellRootConfig {
                snapshot: ChromeSnapshot {
                    surface_key: key.to_owned(),
                    ..Default::default()
                },
                windows_desktop: true,
                title: key.to_owned(),
                preferred_size: (800, 600),
            };
            let nsh_engine::App::Js(bundle) = shell_root_with_mode(
                &channel,
                config.snapshot.clone(),
                ShellHostMode::WindowsDesktopWindow,
                config.title.clone(),
                config.preferred_size,
                None,
            ) else {
                panic!("expected Solid Glass root");
            };
            let grants = bundle.policy.access().declared;
            assert!(grants.application && grants.windows.is_some());
            let params = channel.params();
            assert_eq!(params["snapshot"]["surface_key"], key);
            assert_eq!(params.contains_key("icon"), key != "alpha.demo.dweb");
            assert_eq!(params["windows_desktop"], true);
        }
    }

    #[test]
    fn root_declares_only_the_versioned_chrome_host_grants() {
        let channel = nsh_engine::HostChannel::new();
        let snapshot = ChromeSnapshot {
            surface_key: crate::modules::BROWSER.to_owned(),
            ..Default::default()
        };
        let nsh_engine::App::Js(bundle) = shell_root(&channel, snapshot.clone()) else {
            panic!("expected Solid Glass root");
        };
        assert_eq!(
            channel.params()["snapshot"]["surface_key"],
            snapshot.surface_key
        );
        assert!(bundle.policy.harden);
        let access = bundle.policy.access();
        assert!(access.allows_host(CMD_CHROME_ACTION));
        assert!(access.allows_host(CMD_CHROME_LAYOUT));
        assert!(!access.allows_host("dweb.window.v1.action"));
        assert!(!access.allows_host("dweb.taskbar.action"));
        assert!(access.declared.windows.is_none());
        assert!(!access.declared.application);
        assert_eq!(crate::ui::model::CEF_NATIVE_COMPONENT, "dweb.cef_view");
        assert_eq!(crate::ui::model::WINDOWS_TITLEBAR_HEIGHT, 40);
    }

    #[test]
    fn packaged_app_icon_overrides_built_in_art_and_is_sent_as_a_data_uri() {
        let icon = crate::bundle::AppIcon {
            mime: "image/svg+xml",
            bytes: std::sync::Arc::new(b"<svg/>".to_vec()),
        };
        let channel = nsh_engine::HostChannel::new();
        let snapshot = ChromeSnapshot {
            surface_key: crate::modules::BROWSER.to_owned(),
            ..Default::default()
        };
        shell_root_with_mode(
            &channel,
            snapshot,
            ShellHostMode::WindowsDesktopWindow,
            "App",
            (800, 600),
            Some(&icon),
        );
        assert_eq!(
            channel.params()["icon"],
            format!(
                "data:image/svg+xml;base64,{}",
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &*icon.bytes)
            )
        );
    }
}
