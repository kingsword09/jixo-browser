use super::local;
use crate::{
    LaunchOptions,
    apps::Catalog,
    bundle::Bundle,
    engine::profiles::ProfileSessionCore,
    library::Library,
    modules::{Link, Registry},
    navigation::AppTarget,
    profile::ProfileName,
};
use cef::*;
use std::{
    path::Path,
    rc::Rc,
    sync::{Arc, MutexGuard},
};

pub struct CefSession {
    pub profile: ProfileName,
    pub context: RequestContext,
    pub library: Arc<Library>,
    core: ProfileSessionCore,
    pub ipc: Option<crate::ipc::Identity>,
}

impl CefSession {
    pub fn module(&self) -> Option<&str> {
        self.core.module()
    }

    pub fn app_target(&self, url: &str) -> Option<AppTarget> {
        self.core.app_target(url)
    }

    pub fn registry(&self) -> MutexGuard<'_, Registry> {
        self.core.registry()
    }

    pub fn parse_link(&self, input: &str) -> Option<Link> {
        self.core.parse_link(input)
    }

    pub fn reserve_bundle_origin(&self, host: &str, bundle: Option<Arc<Bundle>>) -> bool {
        local::register_bundle_origin(&self.context, host, bundle)
    }

    pub fn bind(
        profile: ProfileName,
        context: RequestContext,
        options: &LaunchOptions,
        catalog: &Catalog,
        assets: Option<Arc<Bundle>>,
    ) -> Option<Rc<Self>> {
        let plan = ProfileSessionCore::plan(profile.clone(), options, catalog, assets)
            .map_err(|e| eprintln!("{e}"))
            .ok()?;
        for origin in plan.bundle_origins {
            if !local::register_bundle_origin(&context, &origin.host, origin.bundle) {
                eprintln!("Cannot reserve a local application origin");
                return None;
            }
        }
        if !local::register_local_schemes(
            &context,
            Arc::clone(&plan.core.library),
            plan.core.registry_handle(),
        ) {
            eprintln!("Cannot register local pages for the browser profile");
            return None;
        }
        let ipc = plan
            .core
            .module()
            .and_then(|id| catalog.get(id))
            .and_then(|entry| entry.ipc_identity(&options.profile, &profile, 0));
        let library = Arc::clone(&plan.core.library);
        Some(Rc::new(Self {
            profile,
            context,
            library,
            core: plan.core,
            ipc,
        }))
    }
}

pub fn create_request_context(
    profile: &ProfileName,
    data_dir: &Path,
    handler: &mut RequestContextHandler,
) -> Option<RequestContext> {
    let mut settings = RequestContextSettings::default();
    if let Some(dir) = profile.cache_dir(data_dir) {
        std::fs::create_dir_all(&dir)
            .map_err(|e| eprintln!("Cannot create profile directory: {e}"))
            .ok()?;
        settings.cache_path = CefString::from(dir.to_str()?);
    }
    request_context_create_context(Some(&settings), Some(handler))
}
