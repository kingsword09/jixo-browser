//! Request contexts live on the CEF UI thread. The library and read-only
//! module metadata are shared with the resource handler on the IO thread.
use super::{Shell, current, local};
use cef::*;
use fde2e_browser::{bundle::Bundle, library::Library, modules::Registry, profile::ProfileName};
use std::{collections::HashMap, rc::Rc, sync::Arc};

pub(super) struct Session {
    pub profile: ProfileName,
    pub context: RequestContext,
    pub library: Arc<Library>,
    pub registry: Arc<Registry>,
}

impl Session {
    pub(super) fn bind(
        profile: ProfileName,
        context: RequestContext,
        options: &super::LaunchOptions,
        assets: Option<Arc<Bundle>>,
    ) -> Option<Rc<Self>> {
        let library = match profile.library_dir(&options.data_dir) {
            Some(path) => Library::open(&path),
            None => Library::in_memory(),
        }
        .map_err(|e| eprintln!("Cannot open the browser library: {e}"))
        .ok()?;
        let library = Arc::new(library);
        let mut registry = Registry::default();
        for entry in options.apps.values() {
            let owns_assets = profile == entry.profile(&options.profile);
            if profile == options.profile || owns_assets {
                registry.register(entry.app());
            }
            let bundle = if owns_assets {
                Some(Arc::clone(assets.as_ref()?))
            } else {
                None
            };
            if !local::register_bundle(&context, &entry.host(), bundle) {
                eprintln!("Cannot reserve a local application origin");
                return None;
            }
        }
        let registry = Arc::new(registry);
        if !local::register(&context, Arc::clone(&library), Arc::clone(&registry)) {
            eprintln!("Cannot register local pages for the browser profile");
            return None;
        }
        Some(Rc::new(Self {
            profile,
            context,
            library,
            registry,
        }))
    }
}

pub(super) struct Pending {
    context: RequestContext,
    urls: Vec<String>,
    assets: Option<Arc<Bundle>>,
}

pub(super) type Opening = HashMap<ProfileName, Pending>;

impl Shell {
    pub(super) fn session_for(&self, id: i32) -> Option<Rc<Session>> {
        self.tabs
            .borrow()
            .get(id)
            .map(|tab| Rc::clone(&tab.session))
    }

    pub(super) fn open_private(&self) -> Option<()> {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).ok()?;
        let id = format!("{:032x}", u128::from_le_bytes(random));
        self.open_profile(self.normal.profile.private(&id)?, super::HOME)
    }

    pub(super) fn open_profile(&self, profile: ProfileName, address: &str) -> Option<()> {
        self.open_with_assets(profile, address, None)
    }

    pub(super) fn open_with_assets(
        &self,
        profile: ProfileName,
        address: &str,
        assets: Option<Arc<Bundle>>,
    ) -> Option<()> {
        if profile == self.normal.profile {
            return self.open_in(Rc::clone(&self.normal), address);
        }
        let existing = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .find(|(_, tab)| tab.session.profile == profile)
            .map(|(_, tab)| Rc::clone(&tab.session));
        if let Some(session) = existing {
            return self.open_in(session, address);
        }
        if let Some(pending) = self.opening.borrow_mut().get_mut(&profile) {
            pending.urls.push(address.into());
            return Some(());
        }
        let mut settings = RequestContextSettings::default();
        if let Some(dir) = profile.cache_dir(&self.options.data_dir) {
            std::fs::create_dir_all(&dir)
                .map_err(|e| eprintln!("Cannot create profile directory: {e}"))
                .ok()?;
            settings.cache_path = CefString::from(dir.to_str()?);
        }
        let context = request_context_create_context(
            Some(&settings),
            Some(&mut Ready::new(profile.clone())),
        )?;
        self.opening.borrow_mut().insert(
            profile,
            Pending {
                context,
                urls: vec![address.into()],
                assets,
            },
        );
        Some(())
    }

    fn profile_ready(&self, profile: &ProfileName) {
        let pending = self.opening.borrow_mut().remove(profile);
        let Some(pending) = pending else { return };
        let Some(session) = Session::bind(
            profile.clone(),
            pending.context,
            &self.options,
            pending.assets,
        ) else {
            super::FAILED.set(true);
            self.window.close();
            return;
        };
        for url in pending.urls {
            if self.open_in(Rc::clone(&session), &url).is_none() {
                eprintln!("Cannot create a tab in this profile");
            }
        }
    }
}

wrap_request_context_handler! {
    struct Ready { profile: ProfileName }
    impl RequestContextHandler {
        fn on_request_context_initialized(&self, _context: Option<&mut RequestContext>) {
            // Initialization may occur synchronously inside create_context.
            // Finish on the next UI turn after the queue owns the new context.
            post_task(ThreadId::UI, Some(&mut StartViews::new(self.profile.clone())));
        }
    }
}

wrap_task! {
    struct StartViews { profile: ProfileName }
    impl Task {
        fn execute(&self) {
            if let Some(shell) = current() {
                shell.profile_ready(&self.profile);
            }
        }
    }
}
