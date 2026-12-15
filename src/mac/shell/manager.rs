//! Host-only local package management. Navigation requests never perform a
//! write on the IO thread. The active tab and document must survive dispatch.
use super::{Shell, current, local};
use cef::*;
use fde2e_browser::{
    apps::{Catalog, Entry, Review},
    modules::{MANAGER, ManagerAction, Registry},
};
use std::{cell::Cell, path::PathBuf, rc::Rc};

fn native_fixture(root: &std::path::Path, name: &str) -> Option<PathBuf> {
    let folder = root.file_name()?.to_str()?;
    folder
        .starts_with("fde2e-native-")
        .then(|| root.join(format!("{folder}-{name}")))
}

#[derive(Default)]
pub(super) struct State {
    pub writing: Cell<bool>,
    checking: Cell<bool>,
    pub picker_calls: Cell<u8>,
    pub dismissed: Cell<bool>,
}

impl Shell {
    fn manager_document(&self, id: i32) -> Option<u64> {
        if self.tabs.borrow().active() != Some(id) {
            return None;
        }
        let tab = self.active()?;
        if !Rc::ptr_eq(&tab.session, &self.normal) || !tab.address.starts_with(MANAGER) {
            return None;
        }
        tab.scripts.document()
    }

    pub(super) fn manager_click(&self, id: i32, source: &str, target: &str) {
        let Some(document) = self.manager_document(id) else {
            return;
        };
        let action = self
            .normal
            .registry()
            .manager_action(id, source, target, true);
        if let Some(action) = action {
            post_task(ThreadId::UI, Some(&mut Manage::new(id, document, action)));
        }
    }

    fn manager_notice(&self, message: String) {
        self.normal.registry().notice(message);
        self.navigate(MANAGER);
    }

    fn handle_manager(&self, id: i32, document: u64, action: &ManagerAction) {
        if self.manager_document(id) != Some(document)
            || self.manager.writing.get()
            || self.manager.checking.get()
        {
            return;
        }
        match action {
            ManagerAction::Choose => {
                let Some(host) = self
                    .active()
                    .and_then(|t| t.view.browser())
                    .and_then(|b| b.host())
                else {
                    return;
                };
                self.manager.checking.set(true);
                let mut callback = Selected::new(id, document);
                let mut default_path = None;
                if let Some(root) = &self.options.manager_test {
                    let count = self.manager.picker_calls.get();
                    self.manager.picker_calls.set(count.saturating_add(1));
                    // Open and cancel the actual system panel first. Deterministic
                    // selections exercise the same callback on test-owned files.
                    if self.options.native_picker_test {
                        let name = if count <= 2 {
                            "initial.json"
                        } else {
                            "update.json"
                        };
                        let Some(file) = native_fixture(root, name) else {
                            return;
                        };
                        default_path = Some(CefString::from(file.to_string_lossy().as_ref()));
                        println!("Native manifest panel {} requested", count + 1);
                    } else if count > 0 {
                        let path = root.join(if count <= 2 {
                            "initial.json"
                        } else {
                            "update.json"
                        });
                        let mut paths = CefStringList::new();
                        paths.append(&path.to_string_lossy());
                        callback.on_file_dialog_dismissed(Some(&mut paths));
                        return;
                    }
                }
                let mut filters = CefStringList::new();
                filters.append(".json");
                host.run_file_dialog(
                    FileDialogMode::OPEN,
                    Some(&CefString::from("选择应用清单 metadata.json")),
                    default_path.as_ref(),
                    Some(&mut filters),
                    Some(&mut callback),
                );
            }
            ManagerAction::Remove(app_id) => {
                let review = self.apps.borrow().get(app_id).map(Review::remove);
                if let Some(result) = review {
                    self.present_review(id, document, result);
                }
            }
            ManagerAction::Decide { token, confirm } => {
                let review = self.normal.registry().take_review(id, token);
                let Some(review) = review else {
                    return;
                };
                if !confirm {
                    self.manager_notice("已取消操作".into());
                    return;
                }
                let app_id = &review.app().id;
                if let Some(entry) = self.apps.borrow().get(app_id) {
                    let profile = entry.profile(&self.normal.profile);
                    if self
                        .tabs
                        .borrow()
                        .entries()
                        .iter()
                        .any(|(_, t)| t.session.profile == profile)
                        || self.opening.borrow().contains_key(&profile)
                        || self.loading_apps.borrow().contains(app_id)
                    {
                        self.manager_notice("请先关闭此应用的所有标签页，再重新操作。".into());
                        return;
                    }
                }
                self.manager.writing.set(true);
                if post_task(
                    ThreadId::FILE_USER_BLOCKING,
                    Some(&mut Commit::new(
                        id,
                        document,
                        self.options.catalog_dir(),
                        review,
                    )),
                ) == 0
                {
                    self.manager.writing.set(false);
                    self.manager_notice("无法启动安装任务".into());
                }
            }
        }
    }

    fn present_review(&self, id: i32, document: u64, result: Result<Review, String>) {
        self.manager.checking.set(false);
        if self.manager_document(id) != Some(document) {
            return;
        }
        match result {
            Ok(review) => {
                let url = self.normal.registry().request_review(id, review);
                self.navigate(&url);
            }
            Err(e) => self.manager_notice(format!("无法检查安装包。{e}")),
        }
    }

    fn apply_change(
        &self,
        id: i32,
        document: u64,
        app_id: &str,
        label: &str,
        result: Result<Option<Entry>, String>,
    ) {
        self.manager.writing.set(false);
        let message = match result {
            Err(e) => format!("操作失败。{e}"),
            Ok(entry) => {
                if let Some(entry) = entry {
                    // Newly installed origins must be reserved in all live
                    // contexts, even ones that cannot discover this app.
                    let mut registered = std::collections::HashSet::new();
                    for session in std::iter::once(Rc::clone(&self.normal)).chain(
                        self.tabs
                            .borrow()
                            .entries()
                            .iter()
                            .map(|(_, tab)| Rc::clone(&tab.session)),
                    ) {
                        if registered.insert(session.profile.clone())
                            && !local::register_bundle(&session.context, &entry.host(), None)
                        {
                            eprintln!("Cannot reserve {} in an existing context", entry.host());
                        }
                    }
                    self.apps.borrow_mut().insert(app_id.into(), entry);
                } else {
                    self.apps.borrow_mut().remove(app_id);
                }
                let mut registry = Registry::default();
                registry.enable_management();
                registry.enable_desktop();
                for entry in self.apps.borrow().values() {
                    registry.add(entry);
                }
                *self.normal.registry() = registry;
                self.reload_desk();
                format!("已{label} {app_id}")
            }
        };
        self.normal.registry().notice(message);
        if self.manager_document(id) == Some(document) {
            self.navigate(MANAGER);
        }
    }
}

wrap_task! {
    struct Manage {id:i32,document:u64,action:ManagerAction}
    impl Task {
        fn execute(&self) {
            if let Some(shell)=current(){shell.handle_manager(self.id,self.document,&self.action);}
        }
    }
}

wrap_run_file_dialog_callback! {
    struct Selected {id:i32,document:u64}
    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self,paths:Option<&mut CefStringList>){
            let Some(shell)=current() else{return;};
            // CefString::default() converts to a null pointer. The CEF
            // list API writes through a real cef_string_t out parameter.
            let mut value=CefString::from("");
            let output:*mut cef::sys::cef_string_utf16_t=(&mut value).into();
            let selected=!output.is_null() && paths.is_some_and(|list| string_list_size(Some(list))==1
                && string_list_value(Some(list),0,Some(&mut value))!=0);
            if !selected || shell.manager_document(self.id)!=Some(self.document) {
                shell.manager.checking.set(false);
                shell.manager.dismissed.set(true);
                return;
            }
            let path=PathBuf::from(value.to_string());
            if let Some(root)=&shell.options.manager_test {
                let call=shell.manager.picker_calls.get();
                let name=if call<=3{"initial.json"}else{"update.json"};
                let expected=if shell.options.native_picker_test {
                    native_fixture(root,name).and_then(|p|p.canonicalize().ok())
                } else {root.join(name).canonicalize().ok()};
                if call<2 || path.canonicalize().ok().is_none_or(|p|Some(&p)!=expected.as_ref()) {
                    shell.manager.checking.set(false);
                    eprintln!("Unexpected package choice in the isolated test");
                    super::Action::Quit.later();
                    return;
                }
                if shell.options.native_picker_test {
                    println!("Native CEF selection verified: {name}");
                } else {
                    println!("Fixture selection delivered through CEF callback: {name}");
                }
            }
            let catalog=shell.apps.borrow().clone();
            if post_task(ThreadId::FILE_USER_BLOCKING,Some(&mut Inspect::new(self.id,self.document,path,catalog)))==0 {
                shell.manager.checking.set(false);
                shell.manager_notice("无法启动安装包检查".into());
            }
        }
    }
}

wrap_task! {
    struct Inspect {id:i32,document:u64,path:PathBuf,catalog:Catalog}
    impl Task {
        fn execute(&self){
            let result=Review::inspect(&self.path,&self.catalog);
            post_task(ThreadId::UI,Some(&mut Present::new(self.id,self.document,result)));
        }
    }
}
wrap_task! {
    struct Present {id:i32,document:u64,result:Result<Review,String>}
    impl Task {
        fn execute(&self){
            if let Some(shell)=current(){shell.present_review(self.id,self.document,self.result.clone());}
        }
    }
}
wrap_task! {
    struct Commit {id:i32,document:u64,directory:PathBuf,review:Review}
    impl Task {
        fn execute(&self){
            let result=self.review.commit(&self.directory);
            post_task(ThreadId::UI,Some(&mut Apply::new(self.id,self.document,self.review.app().id.clone(),self.review.label().to_owned(),result)));
        }
    }
}
wrap_task! {
    struct Apply {id:i32,document:u64,app_id:String,label:String,result:Result<Option<Entry>,String>}
    impl Task {
        fn execute(&self){
            if let Some(shell)=current(){shell.apply_change(self.id,self.document,&self.app_id,&self.label,self.result.clone());}
        }
    }
}
