use super::{Action, Command, Driver, SMOKE_PASSED, Shell, click};
use crate::mac::shell::current;
use cef::*;
use fde2e_browser::modules::{DIRECTORY, MANAGER};
use std::path::Path;

const OPEN: &str = "dweb://open?app_id=local.demo.dweb";
const LOOKUP: &str = r#"(async () => {
  const app = await (await fetch("/query?app_id=local.demo.dweb")).json();
  const apps = await (await fetch("/search?category=application")).json();
  const a = document.querySelector('a[href="dweb://open?app_id=local.demo.dweb"]');
  if (app === null) return !a && apps.length === 2 && apps[0].id === "web.browser.dweb" && apps[1].id === "jmm.browser.dweb";
  if (app.id !== "local.demo.dweb" || app.short_name !== "Demo" || app.version !== "1.0.0" ||
      app.bundle_url || app.server || app.dweb_permissions.length || app.dweb_deeplinks.length ||
      apps.length < 3 || !apps.some(m=>m.id===app.id) || !a || !a.textContent.includes(app.short_name))
    throw Error("Unexpected directory record");
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const r = a.getBoundingClientRect();
  return [Math.floor(r.x + r.width/2), Math.floor(r.y + r.height/2)];
})()"#;

const MANAGER_LOOKUP: &str = r#"(async () => {
  if (!isSecureContext || location.origin !== "https://jmm.browser.dweb") throw Error("manager origin");
  const policy = (await fetch("/")).headers.get("Content-Security-Policy");
  if (!policy?.split("; ").includes("frame-ancestors 'none'")) throw Error("manager framing policy");
  const installed = await (await fetch("/isInstalled?app_id=local.demo.dweb")).json();
  const unknown = await (await fetch("/isInstalled?app_id=unknown.dweb")).json();
  if (unknown !== false || (await fetch("/isInstalled?app_id=local.demo.dweb&app_id=x")).status !== 400 ||
      (await fetch("/uninstall?app_id=local.demo.dweb")).status !== 404 ||
      (await fetch("/install",{method:"POST"})).status !== 405) throw Error("manager contract");
  const link = document.querySelector('a[href="/detail?app_id=local.demo.dweb"]');
  if (!installed) return !link && !!document.querySelector('.empty') && !document.querySelector('.row');
  if (!link || !link.textContent.includes("Local demo") || document.querySelectorAll(".row").length !== 2) throw Error("manager list");
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const r=link.getBoundingClientRect();
  return [Math.floor(r.x+r.width/2), Math.floor(r.y+r.height/2)];
})()"#;
const DETAIL: &str = r#"(async () => {
  const body = document.body.textContent;
  if (!body.includes("local.demo.dweb") || !body.includes("1.0.0") || !body.includes("__SIZE__ 字节") ||
      document.querySelector("code")?.textContent !== "__HASH__" || body.includes("metadata.json")) throw Error("app detail");
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const r = document.querySelector('a[href="dweb://open?app_id=local.demo.dweb"]').getBoundingClientRect();
  return [Math.floor(r.x+r.width/2), Math.floor(r.y+r.height/2)];
})()"#;

fn outbound(shell: &Shell, case: &str) -> String {
    format!("{}outbound?case={case}&token=a%2Bb#here", shell.options.url)
}

fn prepare_link(
    scripts: &super::super::javascript::Scripts,
    browser: &Browser,
    url: &str,
    popup: bool,
) {
    let url = serde_json::to_string(url).unwrap();
    let code = format!(
        r#"(async()=>{{
        const a=document.createElement('a');
        a.href={url};
        if ({popup}) a.target='_blank';
        a.style.cssText='position:fixed;top:8px;left:8px;z-index:100;width:180px;height:42px';
        a.textContent='Open link';
        document.querySelector('#outbound')?.remove();
        a.id='outbound';
        document.body.append(a);
        await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
        const r=a.getBoundingClientRect();
        return [Math.floor(r.x+r.width/2),Math.floor(r.y+r.height/2)];
    }})()"#
    );
    scripts.evaluate(browser, &code, 5000, capture);
}

fn click_reply(driver: &Driver, browser: &Browser) -> bool {
    let values = driver.replies.take();
    let Some([x, y]) = values
        .first()
        .and_then(|(_, r)| r.as_ref().ok())
        .and_then(|v| serde_json::from_str::<[i32; 2]>(v).ok())
    else {
        eprintln!(
            "Unexpected application lookup at {} {values:?}",
            driver.stage.get()
        );
        Action::Quit.later();
        return false;
    };
    click(browser, x, y);
    true
}

fn capture(result: fde2e_browser::javascript::Outcome) {
    if let Some(shell) = current() {
        shell.test.replies.borrow_mut().push(("bundle", result));
    }
}

fn enter_link(shell: &Shell) {
    shell.perform(Action::Edit);
    shell
        .surface()
        .controls
        .address
        .set_text(Some(&CefString::from(OPEN)));
    shell.surface().window.send_key_press(13, 0);
}

impl Driver {
    pub(super) fn bundle_step(&self, shell: &Shell) {
        let Some(bundle) = shell
            .options
            .selected_app
            .as_ref()
            .and_then(|id| shell.options.apps.get(id))
        else {
            return;
        };
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let stage = self.stage.get();
        let ready = browser.is_loading() == 0;
        let profile = bundle.profile(&shell.normal.profile);
        let count = shell.tabs.borrow().entries().len();
        let in_app = ready
            && tab.title == "bundle-ready"
            && tab.session.profile == profile
            && browser.identifier() == self.original.get()
            && tab.address == bundle.origin();
        let directory = ready && tab.address == DIRECTORY && tab.title == "DWeb 模块";
        let success = || matches!(self.replies.take().pop(),Some((_,Ok(value))) if value=="true");
        let manager = ready && tab.address == MANAGER && tab.title == "安装管理";
        let mut progress = true;
        match stage {
            0 if ready
                && tab.address == bundle.origin()
                && tab.session.profile == profile
                && tab.title == "bundle-ready" =>
            {
                let Some(context) = browser.host().and_then(|host| host.request_context()) else {
                    return;
                };
                let cache = CefString::from(&context.cache_path()).to_string();
                let expected = profile
                    .cache_dir(&shell.options.data_dir)
                    .and_then(|p| p.canonicalize().ok());
                if expected.is_none()
                    || Path::new(&cache).canonicalize().ok() != expected
                    || context.is_sharing_with(Some(&mut shell.normal.context.clone())) != 0
                {
                    eprintln!("Unexpected web bundle context");
                    Action::Quit.later();
                    return;
                }
                self.original.set(browser.identifier());
                tab.scripts.evaluate(
                    &browser,
                    "(window.instanceMarker=42,window.bundleReport)",
                    5000,
                    capture,
                );
            }
            1 if !self.replies.borrow().is_empty() => {
                let Some((_, Ok(report))) = self.replies.take().pop() else {
                    Action::Quit.later();
                    return;
                };
                println!("Bundle report {report}");
                let url = outbound(shell, "silent");
                let script = format!("setTimeout(()=>location.assign({url:?}),0)");
                if let Some(frame) = browser.main_frame() {
                    frame.execute_java_script(Some(&CefString::from(script.as_str())), None, 1);
                }
            }
            2 if self.polls.get() >= 4 && in_app && count == 2 => {
                prepare_link(
                    &tab.scripts,
                    &browser,
                    "https://www.other.dweb/unavailable",
                    false,
                );
            }
            3 | 5 | 8 | 11 | 14 if !self.replies.borrow().is_empty() => {
                if !click_reply(self, &browser) {
                    return;
                }
            }
            4 | 7 | 10 | 13 if in_app && count == 2 && self.polls.get() >= 3 => {
                let target = match stage {
                    4 => outbound(shell, "direct"),
                    7 => outbound(shell, "popup"),
                    10 => {
                        let mut url = url::Url::parse("dweb://openinbrowser").unwrap();
                        url.query_pairs_mut()
                            .append_pair("url", &outbound(shell, "dweb"));
                        url.to_string()
                    }
                    _ => bundle.origin() + "second.html",
                };
                prepare_link(&tab.scripts, &browser, &target, matches!(stage, 7 | 13));
            }
            6 | 9 | 12 | 17
                if ready && count == 3 && tab.session.profile == shell.normal.profile =>
            {
                let case = match stage {
                    6 => "direct",
                    9 => "popup",
                    12 => "dweb",
                    _ => "typed",
                };
                if tab.address != outbound(shell, case)
                    || tab.title != format!("ordinary-outbound-{case}")
                {
                    progress = false;
                } else {
                    println!("CEF application {case} opened in ordinary profile without opener");
                    shell.perform(Action::Close(browser.identifier()));
                }
            }
            15 if ready
                && count == 3
                && tab.title == "bundle-shared"
                && tab.session.profile == profile
                && browser.identifier() != self.original.get() =>
            {
                println!("CEF same-origin popup retained application storage");
                shell.perform(Action::Close(browser.identifier()));
            }
            16 if in_app && count == 2 => {
                shell.perform(Action::Edit);
                shell
                    .surface()
                    .controls
                    .address
                    .set_text(Some(&CefString::from(outbound(shell, "typed").as_str())));
                shell.surface().window.send_key_press(13, 0);
            }
            18 if in_app && count == 2 => {
                println!("CEF application survived automatic navigation and unrelated DWeb link");
                let mut url = url::Url::parse("dweb://openinbrowser").unwrap();
                url.query_pairs_mut()
                    .append_pair("url", &outbound(shell, "dweb-popup"));
                prepare_link(&tab.scripts, &browser, url.as_str(), true);
            }
            19 if !self.replies.borrow().is_empty() => {
                if !click_reply(self, &browser) {
                    return;
                }
            }
            20 if ready
                && count == 3
                && tab.session.profile == shell.normal.profile
                && tab.address == outbound(shell, "dweb-popup")
                && tab.title == "ordinary-outbound-dweb-popup" =>
            {
                println!("CEF application DWeb popup opened without opener");
                shell.perform(Action::Close(browser.identifier()));
            }
            21 if in_app && count == 2 => shell.perform(Action::New),
            22 if ready && tab.title == "Dweb Browser" && tab.session.profile == profile => {
                shell.navigate(&(bundle.origin() + "second.html"));
            }
            23 if ready
                && tab.title == "bundle-shared"
                && browser.identifier() != self.original.get()
                && tab.session.profile == profile =>
            {
                println!("CEF application cache path and cross-tab web storage confirmed");
                shell.perform(Action::NewNormal);
            }
            24 if ready
                && tab.title == "Dweb Browser"
                && tab.session.profile == shell.normal.profile =>
            {
                // Navigate the same URL in the ordinary browser, which has
                // only a local denial handler for this application host.
                shell.navigate(&(bundle.origin() + "second.html"));
            }
            25 if ready
                && tab.address == bundle.origin() + "second.html"
                && tab.title == "DWeb 404"
                && tab.session.profile == shell.normal.profile =>
            {
                tab.scripts.evaluate(&browser,
                    "[performance.getEntriesByType('navigation')[0].responseStatus,location.origin,document.getElementById('app-marker') !== null,document.cookie,localStorage.getItem('test')]",
                    5000,
                    capture);
            }
            26 if !self.replies.borrow().is_empty() => {
                let values = self.replies.take();
                let isolated = values
                    .first()
                    .and_then(|(_, r)| r.as_ref().ok())
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                    .is_some_and(|v| {
                        v == serde_json::json!([
                            404,
                            bundle.origin().trim_end_matches('/'),
                            false,
                            "",
                            null
                        ])
                    });
                if !isolated {
                    eprintln!("Ordinary browser received a module asset: {values:?}");
                    Action::Quit.later();
                    return;
                }
                println!("CEF application assets unavailable in the ordinary browser");
                shell.perform(Action::Modules);
            }
            27 if directory && tab.session.profile == shell.normal.profile => {
                tab.scripts.evaluate(&browser, LOOKUP, 5000, capture);
            }
            28 if !self.replies.borrow().is_empty() => {
                if !click_reply(self, &browser) {
                    return;
                }
            }
            29 if ready
                && tab.title == "bundle-ready"
                && browser.identifier() == self.original.get()
                && count == 4 =>
            {
                tab.scripts
                    .evaluate(&browser, "window.instanceMarker===42", 5000, capture);
            }
            30 if !self.replies.borrow().is_empty() => {
                if !success() {
                    eprintln!("Running application document was replaced");
                    Action::Quit.later();
                    return;
                }
                println!("CEF application directory click restored the live document");
                shell.perform(Action::Close(browser.identifier()));
            }
            31 if tab.title == "bundle-shared" && tab.session.profile == profile && count == 3 => {
                shell.perform(Action::Close(browser.identifier()));
            }
            32 if directory && count == 2 && shell.closing.borrow().is_empty() => {
                enter_link(shell);
            }
            33 if ready
                && tab.title == "bundle-ready"
                && tab.session.profile == profile
                && count == 3
                && browser.identifier() != self.original.get() =>
            {
                tab.scripts.evaluate(&browser,"window.instanceMarker===undefined && !window.bundleReport.empty && window.bundleReport.serviceWorker==='worker-intercepted'",5000,capture);
            }
            34 if !self.replies.borrow().is_empty() => {
                if !success() {
                    eprintln!("Invalid reopened application document or storage");
                    Action::Quit.later();
                    return;
                }
                self.original.set(browser.identifier());
                println!("CEF application reopened with retained storage");
                shell.perform(Action::NewPrivate);
            }
            35 if ready && tab.session.profile.is_private() && tab.title == "Dweb Browser" => {
                shell.perform(Action::Modules);
            }
            36 if directory && tab.session.profile.is_private() => {
                tab.scripts.evaluate(&browser, LOOKUP, 5000, capture);
            }
            37 if !self.replies.borrow().is_empty() => {
                if !success() {
                    eprintln!("Private directory exposed a local application");
                    Action::Quit.later();
                    return;
                }
                enter_link(shell);
            }
            38 if self.polls.get() > 6
                && directory
                && tab.session.profile.is_private()
                && count == 4 =>
            {
                println!("CEF private profile cannot discover or reopen the application");
                shell.perform(Action::Manager);
            }
            39 if manager && tab.session.profile.is_private() => {
                tab.scripts
                    .evaluate(&browser, MANAGER_LOOKUP, 5000, capture);
            }
            40 if !self.replies.borrow().is_empty() => {
                let id = shell
                    .tabs
                    .borrow()
                    .entries()
                    .iter()
                    .find(|(_, t)| {
                        t.session.profile == shell.normal.profile && t.address == DIRECTORY
                    })
                    .map(|(id, _)| *id);
                let Some(id) = id.filter(|_| success()) else {
                    eprintln!("Unexpected private installation manager");
                    Action::Quit.later();
                    return;
                };
                shell.perform(Action::Select(id));
            }
            41 if directory && tab.session.profile == shell.normal.profile => {
                shell.perform(Action::Manager);
            }
            42 if manager && tab.session.profile == shell.normal.profile => {
                tab.scripts
                    .evaluate(&browser, MANAGER_LOOKUP, 5000, capture);
            }
            43 if !self.replies.borrow().is_empty() => {
                if bundle.installation().is_none() {
                    if success() {
                        println!("CEF manager excluded preview and private apps");
                        SMOKE_PASSED.set(true);
                    } else {
                        eprintln!("Unexpected preview installation status");
                    }
                    Action::Quit.later();
                    return;
                }
                if !click_reply(self, &browser) {
                    return;
                }
            }
            44 if ready
                && tab.title == "应用详情"
                && tab.address == format!("{MANAGER}detail?app_id=local.demo.dweb") =>
            {
                let Some((hash, size)) = bundle.installation() else {
                    Action::Quit.later();
                    return;
                };
                let probe = DETAIL
                    .replace("__SIZE__", &size.to_string())
                    .replace("__HASH__", hash);
                tab.scripts.evaluate(&browser, &probe, 5000, capture);
            }
            45 if !self.replies.borrow().is_empty() => {
                if !click_reply(self, &browser) {
                    return;
                }
            }
            46 if ready
                && tab.title == "bundle-ready"
                && tab.session.profile == profile
                && browser.identifier() == self.original.get()
                && count == 5 =>
            {
                println!("CEF manager verified status, app details and reactivation");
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
            if self.polls.get() > 185 || tab.title.starts_with("bundle-error") {
                eprintln!(
                    "Bundle stage {stage} failed, title {}, address {}",
                    tab.title, tab.address
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 75);
    }
}
