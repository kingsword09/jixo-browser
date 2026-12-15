use super::{Action, Command, Driver, SMOKE_PASSED, Shell, click};
use crate::mac::shell::current;
use cef::*;
use fde2e_browser::modules::DIRECTORY;

// The read happens in the actual document with its normal origin and CSP.
const QUERY: &str = r#"(async () => {
  if (location.origin !== 'https://dns.std.dweb' || !isSecureContext) throw Error('origin');
  async function get(path, status = 200, method = 'GET') {
    const r = await fetch(path,{method});
    if (r.status !== status || !r.headers.get('Content-Type')?.startsWith('application/json')) {
      throw Error(path + ' returned ' + r.status + ' ' + r.headers.get('Content-Type'));
    }
    return r.json();
  }
  const browser = await get('/query?app_id=web.browser.dweb');
  const name = await get('/queryDeeplink?deeplink='+encodeURIComponent('dweb://openinbrowser?url=https://example.org'));
  const open = await get('/queryDeeplink?deeplink=dweb%3A%2F%2Fopen');
  const apps = await get('/search?category=application');
  if (browser.id !== 'web.browser.dweb' || name.mmid !== browser.id ||
      open.mmid !== 'dns.std.dweb' || apps.length !== 2 || apps[0].id !== browser.id || apps[1].id !== 'jmm.browser.dweb' ||
      !browser.dweb_deeplinks.includes('dweb://search')) throw Error('ownership');
  if (await get('/query?app_id=not-installed.dweb') !== null) throw Error('unknown app');
  await get('/query',400);
  await get('/query?app_id=dns.std.dweb',405,'POST');
  await get('/open?app_id=web.browser.dweb',404);
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const r = document.querySelector('a[href="dweb://open?app_id=web.browser.dweb"]').getBoundingClientRect();
  return [Math.floor(r.x + r.width / 2), Math.floor(r.y + r.height / 2)];
})()"#;

impl Driver {
    pub(super) fn modules_step(&self, shell: &Shell) {
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let title = tab.title.as_str();
        let ready = browser.is_loading() == 0;
        let stage = self.stage.get();
        let mut progress = true;
        match stage {
            1 if ready && title == "module-origin-blocked" => {
                self.original.set(browser.identifier());
                shell.perform(Action::Modules);
            }
            2 if ready && tab.address == DIRECTORY && title == "DWeb 模块" => {
                tab.scripts.evaluate(&browser, QUERY, 5000, |result| {
                    if let Some(shell) = current() {
                        shell.test.replies.borrow_mut().push(("lookup", result));
                    }
                });
            }
            3 if !self.replies.borrow().is_empty() => {
                let replies = self.replies.take();
                let coords = replies
                    .first()
                    .and_then(|(_, v)| v.as_ref().ok())
                    .and_then(|v| serde_json::from_str::<[i32; 2]>(v).ok());
                let Some([x, y]) = coords else {
                    eprintln!("Module fetch failed {replies:?}");
                    Action::Quit.later();
                    return;
                };
                println!(
                    "CEF module queries, owner, category, errors and origin isolation confirmed"
                );
                click(&browser, x, y);
            }
            4 if ready
                && title == "Dweb Browser"
                && shell.tabs.borrow().entries().len() == 2
                && browser.identifier() != self.original.get() =>
            {
                shell.perform(Action::Close(browser.identifier()));
            }
            5 if ready && title == "DWeb 模块" && browser.identifier() == self.original.get() => {
                shell.perform(Action::NewPrivate);
            }
            6 if ready && tab.session.profile.is_private() && title == "Dweb Browser" => {
                shell.perform(Action::Edit);
                shell
                    .surface()
                    .controls
                    .address
                    .set_text(Some(&CefString::from("file://dns.std.dweb/")));
                shell.surface().window.send_key_press(13, 0);
            }
            7 if ready
                && tab.session.profile.is_private()
                && title == "DWeb 模块"
                && tab.address == DIRECTORY =>
            {
                println!("CEF module open and private directory confirmed");
                SMOKE_PASSED.set(true);
                Action::Quit.later();
                return;
            }
            _ => progress = false,
        }
        if progress {
            self.advance();
        } else {
            self.polls.set(self.polls.get() + 1);
            if self.polls.get() > 110 {
                eprintln!(
                    "Module stage {stage} failed, title {title}, address {}",
                    tab.address
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 75);
    }
}
