//! macOS UI-thread profile session management backed by `engine::profiles` and
//! `engine::cef::profiles`.
use super::{Shell, current, local};
use cef::*;
use fde2e_browser::{
    bundle::Bundle,
    engine::{
        cef::profiles::{CefSession, create_request_context},
        profiles::{PendingProfiles, next_private_profile},
    },
    profile::ProfileName,
};
use std::{rc::Rc, sync::Arc};

pub(super) type Session = CefSession;
pub(super) type Opening = PendingProfiles<RequestContext>;

impl Shell {
    pub(super) fn session_for(&self, id: i32) -> Option<Rc<Session>> {
        self.tabs
            .borrow()
            .get(id)
            .map(|tab| Rc::clone(&tab.session))
    }

    pub(super) fn open_private(&self) -> Option<()> {
        let private = next_private_profile(&self.normal.profile)?;
        self.open_profile(private, super::HOME)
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
        if self
            .opening
            .borrow_mut()
            .enqueue_if_pending(&profile, address)
        {
            return Some(());
        }
        let mut handler = Ready::new(profile.clone(), assets.clone());
        let context = create_request_context(&profile, &self.options.data_dir, &mut handler)?;
        self.opening
            .borrow_mut()
            .insert(profile, context, address, assets);
        Some(())
    }

    fn profile_ready(&self, profile: &ProfileName) {
        let pending = self.opening.borrow_mut().take(profile);
        let Some(pending) = pending else { return };
        let Some(session) = Session::bind(
            profile.clone(),
            pending.context,
            &self.options,
            &self.apps.borrow(),
            pending.assets,
        ) else {
            super::FAILED.set(true);
            self.close_all();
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
    struct Ready { profile: ProfileName, assets: Option<Arc<Bundle>> }
    impl RequestContextHandler {
        fn resource_request_handler(&self, _browser:Option<&mut Browser>, _frame:Option<&mut Frame>,
            request:Option<&mut Request>, _navigation:i32, _download:i32,
            _initiator:Option<&CefString>, _disable:Option<&mut i32>) -> Option<ResourceRequestHandler> {
            local::range_request(self.assets.as_ref()?, request?)
        }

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
