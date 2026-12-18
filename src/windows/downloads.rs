//! CEF owns the transfer. Only the per-session ID and a control callback live
//! on the UI thread. No DownloadItem reference survives its callback.
use super::{Action, Command, Page, Shell, current};
use cef::*;
use fde2e_browser::library::Library;
use fde2e_browser::library::downloads::{Control, Status};
use std::sync::Arc;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Transfer {
    library: Arc<Library>,
    row: i64,
    status: Status,
    rendered: Instant,
    callback: Option<DownloadItemCallback>,
}

#[derive(Default)]
pub(super) struct Transfers {
    active: RefCell<HashMap<(i32, u32), Transfer>>,
    refresh_pending: Cell<bool>,
}

impl Transfers {
    pub(super) fn control(&self, library: &Arc<Library>, row: i64, control: Control) {
        let callback = self
            .active
            .borrow()
            .values()
            .find(|transfer| transfer.row == row && Arc::ptr_eq(&transfer.library, library))
            .and_then(|transfer| transfer.callback.clone());
        if current().is_some_and(|s| s.options.navigation_test) {
            println!(
                "Transfer action {control:?} for record {row}, callback {}",
                callback.is_some()
            );
        }
        if let Some(callback) = callback {
            match control {
                Control::Pause => callback.pause(),
                Control::Resume => callback.resume(),
                Control::Cancel => callback.cancel(),
            }
        }
    }

    fn schedule_refresh(&self) {
        if !self.refresh_pending.replace(true) {
            post_delayed_task(
                ThreadId::UI,
                Some(&mut Command::new(Action::RefreshDownloads)),
                120,
            );
        }
    }

    pub(super) fn refresh(&self, shell: &Shell) {
        self.refresh_pending.set(false);
        let views: Vec<_> = shell
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| t.address == Page::Downloads.address())
            .map(|(_, t)| t.view.clone())
            .collect();
        for view in views {
            if let Some(browser) = view.browser() {
                if browser.is_loading() == 0 {
                    browser.reload_ignore_cache();
                } else {
                    self.schedule_refresh();
                }
            }
        }
    }
}

fn destination(shell: &Shell, source: &str, name: &str) -> Option<(PathBuf, bool)> {
    if shell.options.smoke {
        if !shell.options.navigation_test {
            return None;
        }
        let base = shell.options.url.strip_suffix("/first")?;
        let filename = match source.strip_prefix(base)? {
            "/attachment" => "fixture.bin",
            "/cancel-attachment" => "cancel.bin",
            "/dialog-attachment" => {
                return Some((
                    shell.options.data_dir.join("fde2e-dialog-fixture.bin"),
                    true,
                ));
            }
            _ => return None,
        };
        let path = shell.options.data_dir.join(filename);
        return (!path.exists()).then_some((path, false));
    }
    let file = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && !s.starts_with('.') && !s.contains([':', '\\']))
        .unwrap_or("download");
    let profile = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let downloads = PathBuf::from(profile).join("Downloads");
    Some((downloads.join(file), true))
}

wrap_download_handler! {
    pub(in crate::windows) struct WebDownloads;
    impl DownloadHandler {
        fn can_download(&self,_browser:Option<&mut Browser>,url:Option<&CefString>,_method:Option<&CefString>) -> i32 {
            let Some(url)=url else {return 0};
            let url=url.to_string();
            i32::from(matches!(url::Url::parse(&url),Ok(parsed) if matches!(parsed.scheme(),"https"|"http"|"blob"|"data")))
        }

        fn on_before_download(&self,browser:Option<&mut Browser>,item:Option<&mut DownloadItem>,suggestion:Option<&CefString>,callback:Option<&mut BeforeDownloadCallback>) -> i32 {
            let (Some(shell),Some(item),Some(callback))=(current(),item,callback) else {return 0};
            let name=suggestion.map(ToString::to_string).unwrap_or_default();
            let url=CefString::from(&item.url()).to_string();
            let Some((path,show_dialog))=destination(&shell,&url,&name) else {return 0};
            let mime=CefString::from(&item.mime_type()).to_string();
            let Some(browser)=browser else {return 0};
            let Some(session)=shell.session_for(browser.identifier()) else {return 0};
            let library=Arc::clone(&session.library);
            let row=match library.begin_download(&name,&mime,item.total_bytes()) {
                Ok(id)=>id,
                Err(e)=>{eprintln!("Cannot create download record: {e}");return 0}
            };
            shell.transfers.active.borrow_mut().insert((browser.identifier(),item.id()),Transfer{library,row,callback:None,status:Status::Choosing,rendered:Instant::now()});
            callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())),i32::from(show_dialog));
            shell.transfers.schedule_refresh();
            1
        }

        fn on_download_updated(&self,browser:Option<&mut Browser>,item:Option<&mut DownloadItem>,callback:Option<&mut DownloadItemCallback>) {
            let (Some(shell),Some(item))=(current(),item) else {return};
            if item.is_valid()==0 {return;}
            let status=if item.is_complete()!=0 {Status::Complete}
                else if item.is_canceled()!=0 {Status::Canceled}
                else if item.is_interrupted()!=0 {Status::Interrupted}
                else if item.is_paused()!=0 {Status::Paused}
                else if item.is_in_progress()!=0 {Status::Running}
                else {return};
            let Some(browser)=browser else {return};
            let id=(browser.identifier(),item.id());
            let (library,row,redraw)={
                let mut live=shell.transfers.active.borrow_mut();
                // CEF may send the first change before on_before_download.
                let Some(transfer)=live.get_mut(&id) else {return};
                let library=Arc::clone(&transfer.library);
                let row=transfer.row;
                let redraw=status!=transfer.status || transfer.rendered.elapsed()>=Duration::from_secs(2);
                if redraw {
                    if shell.options.navigation_test {println!("Transfer {row} {status:?}, {} bytes",item.received_bytes());}
                    transfer.rendered=Instant::now();
                    transfer.status=status;
                }
                if !status.active() {live.remove(&id);}
                else if let Some(callback)=callback { transfer.callback=Some(callback.clone()); }
                (library,row,redraw)
            };
            let path=CefString::from(&item.full_path()).to_string();
            if let Err(e)=library.update_download(row,status,item.received_bytes(),item.total_bytes(),&path) {
                eprintln!("Cannot update download: {e}");
            }
            if redraw {shell.transfers.schedule_refresh();}
        }
    }
}
