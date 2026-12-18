//! Engine-neutral profile session planning, origin ownership, library storage
//! selection, and pending-profile coalescing.
use crate::{
    LaunchOptions,
    apps::Catalog,
    bundle::Bundle,
    library::Library,
    modules::{Link, Registry},
    navigation::{self, AppTarget},
    profile::ProfileName,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

/// Describes one HTTPS application origin that must be registered on an engine
/// storage context. When `bundle` is `None`, the origin is reserved and must
/// return a local 404 denial rather than falling back to network DNS.
pub struct OriginRegistration {
    pub host: String,
    pub bundle: Option<Arc<Bundle>>,
}

/// Pure core data owned by an active profile session regardless of WebView engine.
pub struct ProfileSessionCore {
    pub profile: ProfileName,
    pub library: Arc<Library>,
    app_host: Option<String>,
    registry: Arc<Mutex<Registry>>,
}

/// Result of planning a profile session before binding it to an engine context.
pub struct ProfileSessionPlan {
    pub core: ProfileSessionCore,
    pub bundle_origins: Vec<OriginRegistration>,
}

impl ProfileSessionCore {
    pub fn plan(
        profile: ProfileName,
        options: &LaunchOptions,
        catalog: &Catalog,
        assets: Option<Arc<Bundle>>,
    ) -> Result<ProfileSessionPlan, String> {
        let library = match profile.library_dir(&options.data_dir) {
            Some(path) => Library::open(&path),
            None => Library::in_memory(),
        }
        .map_err(|e| format!("Cannot open the browser library: {e}"))?;
        let library = Arc::new(library);
        let mut registry = Registry::default();
        if profile == options.profile {
            registry.enable_desktop();
        }
        if profile == options.profile && (!options.smoke || options.manager_test.is_some()) {
            registry.enable_management();
        }
        let mut app_host = None;
        let mut bundle_origins = Vec::with_capacity(catalog.len());
        for entry in catalog.values() {
            let owns_assets = profile == entry.profile(&options.profile);
            if profile == options.profile || owns_assets {
                registry.add(entry);
            }
            let bundle = if owns_assets {
                app_host = Some(entry.host());
                let Some(assets) = assets.as_ref() else {
                    return Err("Missing verified bundle assets for application profile".into());
                };
                Some(Arc::clone(assets))
            } else {
                None
            };
            bundle_origins.push(OriginRegistration {
                host: entry.host(),
                bundle,
            });
        }
        Ok(ProfileSessionPlan {
            core: Self {
                profile,
                library,
                app_host,
                registry: Arc::new(Mutex::new(registry)),
            },
            bundle_origins,
        })
    }

    pub fn module(&self) -> Option<&str> {
        self.app_host.as_deref()?.strip_prefix("www.")
    }

    pub fn app_host(&self) -> Option<&str> {
        self.app_host.as_deref()
    }

    pub fn app_target(&self, url: &str) -> Option<AppTarget> {
        self.app_host
            .as_deref()
            .map(|host| navigation::app_target(host, url))
    }

    pub fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn registry_handle(&self) -> Arc<Mutex<Registry>> {
        Arc::clone(&self.registry)
    }

    pub fn parse_link(&self, input: &str) -> Option<Link> {
        Link::parse_in(input, &self.registry())
    }
}

/// Generate a fresh private profile derived from `base`.
pub fn next_private_profile(base: &ProfileName) -> Option<ProfileName> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).ok()?;
    let id = format!("{:032x}", u128::from_le_bytes(random));
    base.private(&id)
}

/// Engine-neutral queue for profiles whose native storage context initializes
/// asynchronously. Multiple open requests for the same profile coalesce into
/// one pending entry and drain in FIFO order once ready.
pub struct PendingProfile<C> {
    pub context: C,
    pub urls: Vec<String>,
    pub assets: Option<Arc<Bundle>>,
}

pub struct PendingProfiles<C>(HashMap<ProfileName, PendingProfile<C>>);

impl<C> Default for PendingProfiles<C> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<C> PendingProfiles<C> {
    pub fn contains_key(&self, profile: &ProfileName) -> bool {
        self.0.contains_key(profile)
    }

    pub fn enqueue_if_pending(&mut self, profile: &ProfileName, address: &str) -> bool {
        let Some(pending) = self.0.get_mut(profile) else {
            return false;
        };
        pending.urls.push(address.into());
        true
    }

    pub fn insert(
        &mut self,
        profile: ProfileName,
        context: C,
        first_url: &str,
        assets: Option<Arc<Bundle>>,
    ) {
        self.0.insert(
            profile,
            PendingProfile {
                context,
                urls: vec![first_url.into()],
                assets,
            },
        );
    }

    pub fn take(&mut self, profile: &ProfileName) -> Option<PendingProfile<C>> {
        self.0.remove(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apps::Entry,
        modules::{DESKTOP, MANAGER, MANAGER_ACTIONS},
    };
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::{io::Write, path::PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).unwrap();
        let suffix = u64::from_le_bytes(bytes);
        let dir = std::env::temp_dir().join(format!("fde2e-engine-profiles-{name}-{suffix:x}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_options(data_dir: PathBuf, smoke: bool) -> LaunchOptions {
        let mut args = vec![format!("--data-dir={}", data_dir.display())];
        if smoke {
            args.push("--smoke-test".into());
            args.push("--url=http://127.0.0.1:8080/".into());
        }
        LaunchOptions::parse(args).unwrap()
    }

    fn preview_entry(root: &std::path::Path, id: &str) -> (Entry, Arc<Bundle>) {
        let app_dir = root.join(id);
        std::fs::create_dir_all(&app_dir).unwrap();
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(
            "usr/www/index.html",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"<h1>hello</h1>").unwrap();
        let data = zip.finish().unwrap().into_inner();
        std::fs::write(app_dir.join("app.zip"), &data).unwrap();
        let meta = json!({
            "id": id,
            "name": "Demo",
            "version": "1.0",
            "bundle_url": "./app.zip",
            "bundle_size": data.len(),
            "bundle_hash": format!("sha256:{:x}", Sha256::digest(&data))
        });
        let manifest = app_dir.join("metadata.json");
        std::fs::write(&manifest, meta.to_string()).unwrap();
        let entry = Entry::preview(&manifest).unwrap();
        let bundle = entry.load().unwrap();
        (entry, bundle)
    }

    #[test]
    fn launch_profile_enables_desktop_and_management_while_private_does_not() {
        let dir = temp_dir("launch-and-private");
        let options = make_options(dir.clone(), false);
        let catalog = Catalog::new();
        let choose = format!("{MANAGER_ACTIONS}choose");

        let normal_plan =
            ProfileSessionCore::plan(options.profile.clone(), &options, &catalog, None).unwrap();
        assert_eq!(normal_plan.core.module(), None);
        assert_eq!(normal_plan.core.app_target("https://example.com/"), None);
        assert_eq!(
            normal_plan.core.registry().respond("GET", DESKTOP).status,
            200
        );
        assert!(
            normal_plan
                .core
                .registry()
                .manager_action(1, MANAGER, &choose, true)
                .is_some()
        );
        assert!(normal_plan.bundle_origins.is_empty());

        let private = next_private_profile(&options.profile).unwrap();
        assert!(private.is_private());
        let private_plan = ProfileSessionCore::plan(private, &options, &catalog, None).unwrap();
        assert_eq!(
            private_plan.core.registry().respond("GET", DESKTOP).status,
            404
        );
        assert!(
            private_plan
                .core
                .registry()
                .manager_action(1, MANAGER, &choose, true)
                .is_none()
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn smoke_launch_disables_management_unless_manager_test_enabled() {
        let dir = temp_dir("smoke");
        let options = make_options(dir.clone(), true);
        let catalog = Catalog::new();
        let choose = format!("{MANAGER_ACTIONS}choose");

        let plan =
            ProfileSessionCore::plan(options.profile.clone(), &options, &catalog, None).unwrap();
        assert_eq!(plan.core.registry().respond("GET", DESKTOP).status, 200);
        assert!(
            plan.core
                .registry()
                .manager_action(1, MANAGER, &choose, true)
                .is_none()
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn application_origin_assets_are_granted_only_to_the_owning_profile() {
        let dir = temp_dir("app-origins");
        let options = make_options(dir.clone(), false);
        let (entry_a, bundle_a) = preview_entry(&dir, "alpha.demo.dweb");
        let (entry_b, _bundle_b) = preview_entry(&dir, "beta.demo.dweb");
        let mut catalog = Catalog::new();
        catalog.insert(entry_a.app().id.clone(), entry_a.clone());
        catalog.insert(entry_b.app().id.clone(), entry_b.clone());

        // Normal launch profile reserves both origins without bundle handles.
        let normal =
            ProfileSessionCore::plan(options.profile.clone(), &options, &catalog, None).unwrap();
        assert_eq!(normal.bundle_origins.len(), 2);
        assert!(normal.bundle_origins.iter().all(|o| o.bundle.is_none()));
        assert!(normal.core.registry().contains("alpha.demo.dweb"));
        assert!(normal.core.registry().contains("beta.demo.dweb"));

        // Alpha's profile receives only alpha's bundle and isolates beta.
        let alpha_profile = entry_a.profile(&options.profile);
        std::fs::create_dir_all(alpha_profile.library_dir(&dir).unwrap()).unwrap();
        let alpha =
            ProfileSessionCore::plan(alpha_profile.clone(), &options, &catalog, Some(bundle_a))
                .unwrap();
        assert_eq!(alpha.core.module(), Some("alpha.demo.dweb"));
        assert_eq!(
            alpha
                .core
                .app_target("https://www.alpha.demo.dweb/index.html"),
            Some(AppTarget::Internal)
        );
        assert_eq!(
            alpha.core.app_target("https://example.com/"),
            Some(AppTarget::Browser)
        );
        assert_eq!(
            alpha.core.app_target("https://www.beta.demo.dweb/"),
            Some(AppTarget::Deny)
        );
        assert!(alpha.core.registry().contains("alpha.demo.dweb"));
        assert!(!alpha.core.registry().contains("beta.demo.dweb"));
        assert_eq!(
            alpha
                .bundle_origins
                .iter()
                .filter(|o| o.bundle.is_some())
                .map(|o| o.host.as_str())
                .collect::<Vec<_>>(),
            vec!["www.alpha.demo.dweb"]
        );

        // Missing verified assets for an owning app profile fails planning.
        assert!(ProfileSessionCore::plan(alpha_profile, &options, &catalog, None).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pending_profiles_coalesce_urls_and_drain_in_order() {
        let mut pending = PendingProfiles::default();
        let named = ProfileName::browser("work").unwrap();
        assert!(!pending.contains_key(&named));
        assert!(!pending.enqueue_if_pending(&named, "https://one.example/"));

        pending.insert(named.clone(), 42u32, "https://one.example/", None);
        assert!(pending.contains_key(&named));
        assert!(pending.enqueue_if_pending(&named, "https://two.example/"));

        let taken = pending.take(&named).unwrap();
        assert_eq!(taken.context, 42);
        assert_eq!(
            taken.urls,
            vec!["https://one.example/", "https://two.example/"]
        );
        assert!(!pending.contains_key(&named));
    }
}
