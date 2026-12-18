//! Shared CEF UI-thread DWebView JavaScript adapter. CEF owns the protocol
//! connection. No debugging socket or page-callable native function is needed.
use crate::{
    engine::javascript::{
        DEFAULT_SCRIPT_TIMEOUT_MS, DocumentLifecycle, ERR_AGENT_DETACHED, ERR_EVALUATION_TIMED_OUT,
        ERR_VIEW_CLOSED, ScriptEngine, object_call_function,
    },
    javascript::{self, Operation, Outcome},
};
use cef::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

type Callback = Box<dyn FnOnce(Outcome)>;
type Delivery = Rc<RefCell<Option<(Callback, Outcome)>>>;

struct Request {
    operation: Operation,
    done: Callback,
}

impl Request {
    fn finish(self, result: Outcome) {
        // No application callback while CEF is dispatching a protocol reply.
        let delivery = Rc::new(RefCell::new(Some((self.done, result))));
        if post_task(ThreadId::UI, Some(&mut Deliver::new(Rc::clone(&delivery)))) == 0 {
            deliver(&delivery);
        }
    }
}

fn deliver(delivery: &Delivery) {
    let pending = delivery.borrow_mut().take();
    if let Some((done, outcome)) = pending {
        done(outcome);
    }
}

wrap_task! {
    struct Deliver { delivery: Delivery }
    impl Task {
        fn execute(&self) { deliver(&self.delivery); }
    }
}

#[derive(Default)]
struct State {
    registration: RefCell<Option<Registration>>,
    requests: RefCell<HashMap<i32, Request>>,
    lifecycle: DocumentLifecycle,
}

impl State {
    fn cancel(&self, reason: &str) {
        let waiting = self.requests.take();
        for (_, request) in waiting {
            request.finish(Err(reason.into()));
        }
    }

    fn take(&self, id: i32) -> Option<Request> {
        self.requests.borrow_mut().remove(&id)
    }
}

wrap_dev_tools_message_observer! {
    struct Observer { state: Weak<State> }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, _browser:Option<&mut Browser>, id:i32, success:i32, result:Option<&[u8]>) {
            if let Some(state) = self.state.upgrade()
                && let Some(request) = state.take(id) {
                let outcome = request.operation.decode(success!=0, result.unwrap_or_default());
                request.finish(outcome);
            }
        }
        fn on_dev_tools_agent_detached(&self, _browser: Option<&mut Browser>) {
            if let Some(state) = self.state.upgrade() { state.cancel(ERR_AGENT_DETACHED); }
        }
    }
}

wrap_task! {
    struct Expire { state: Weak<State>, id: i32 }
    impl Task {
        fn execute(&self) {
            if let Some(state) = self.state.upgrade()
                && let Some(request) = state.take(self.id) {
                request.finish(Err(ERR_EVALUATION_TIMED_OUT.into()));
            }
        }
    }
}

/// Per-view CEF script handle stored on a browser tab.
#[derive(Clone, Default)]
pub struct CefScripts(Rc<State>);

impl CefScripts {
    pub fn close(&self) {
        self.0.lifecycle.close();
        self.0.cancel(ERR_VIEW_CLOSED);
        self.0.registration.take();
    }

    pub fn lifecycle(&self) -> &DocumentLifecycle {
        &self.0.lifecycle
    }

    pub fn new_document(&self) {
        self.0.lifecycle.new_document();
    }

    pub fn document(&self) -> Option<u64> {
        self.0.lifecycle.document()
    }

    /// Bind this script controller to a concrete CEF `Browser` to obtain an
    /// engine-neutral `ScriptEngine` implementation.
    pub fn bind(&self, browser: &Browser) -> CefScriptView {
        CefScriptView {
            browser: browser.clone(),
            scripts: self.clone(),
        }
    }

    pub fn install(&self, browser: &Browser, code: &str, done: impl FnOnce(Outcome) + 'static) {
        let scripts = self.clone();
        let view = browser.clone();
        let source = javascript::initialize(code);
        self.send(
            browser,
            Operation::EnablePage,
            None,
            "",
            DEFAULT_SCRIPT_TIMEOUT_MS,
            Box::new(move |result| {
                if let Err(error) = result {
                    return done(Err(error));
                }
                scripts.send(
                    &view,
                    Operation::Install,
                    None,
                    &source,
                    DEFAULT_SCRIPT_TIMEOUT_MS,
                    Box::new(done),
                );
            }),
        );
    }

    pub fn evaluate(
        &self,
        browser: &Browser,
        code: &str,
        timeout_ms: i64,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        self.send(
            browser,
            Operation::Evaluate,
            None,
            &javascript::expression(code),
            timeout_ms,
            Box::new(done),
        );
    }

    pub fn retain_object(
        &self,
        browser: &Browser,
        source: &str,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        self.send(
            browser,
            Operation::RetainObject,
            None,
            source,
            DEFAULT_SCRIPT_TIMEOUT_MS,
            Box::new(done),
        );
    }

    pub fn call_object(
        &self,
        browser: &Browser,
        object: &str,
        code: &str,
        done: impl FnOnce(Outcome) + 'static,
    ) {
        let function = object_call_function(code);
        self.send(
            browser,
            Operation::Evaluate,
            Some(object),
            &function,
            DEFAULT_SCRIPT_TIMEOUT_MS,
            Box::new(done),
        );
    }

    pub fn release_object(
        &self,
        browser: &Browser,
        object_id: &str,
        dispose_function: Option<&str>,
    ) {
        if browser.is_valid() != 0
            && let Some(host) = browser.host()
            && let Some(mut params) = dictionary_value_create()
        {
            params.set_string(
                Some(&CefString::from("objectId")),
                Some(&CefString::from(object_id)),
            );
            if let Some(dispose_fn) = dispose_function
                && let Some(mut dispose) = params.copy(0)
            {
                dispose.set_string(
                    Some(&CefString::from("functionDeclaration")),
                    Some(&CefString::from(dispose_fn)),
                );
                host.execute_dev_tools_method(
                    0,
                    Some(&CefString::from("Runtime.callFunctionOn")),
                    Some(&mut dispose),
                );
            }
            host.execute_dev_tools_method(
                0,
                Some(&CefString::from("Runtime.releaseObject")),
                Some(&mut params),
            );
        }
    }

    fn send(
        &self,
        browser: &Browser,
        operation: Operation,
        object: Option<&str>,
        source: &str,
        timeout: i64,
        done: Callback,
    ) {
        let request = Request { operation, done };
        if self.0.lifecycle.is_closed() {
            return request.finish(Err(ERR_VIEW_CLOSED.into()));
        }
        let Some(host) = browser.host() else {
            return request.finish(Err("Missing browser host".into()));
        };
        if self.0.registration.borrow().is_none() {
            let mut observer = Observer::new(Rc::downgrade(&self.0));
            let Some(registration) = host.add_dev_tools_message_observer(Some(&mut observer))
            else {
                return request.finish(Err("Could not observe JavaScript results".into()));
            };
            self.0.registration.replace(Some(registration));
        }
        let Some(mut params) = dictionary_value_create() else {
            return request.finish(Err("Could not create script parameters".into()));
        };
        let (method, key) = match operation {
            Operation::EnablePage => ("Page.enable", ""),
            Operation::RetainObject => ("Runtime.evaluate", "expression"),
            Operation::Install => ("Page.addScriptToEvaluateOnNewDocument", "source"),
            Operation::Evaluate => {
                params.set_bool(Some(&CefString::from("returnByValue")), 1);
                params.set_bool(Some(&CefString::from("awaitPromise")), 1);
                if let Some(object) = object {
                    params.set_string(
                        Some(&CefString::from("objectId")),
                        Some(&CefString::from(object)),
                    );
                    ("Runtime.callFunctionOn", "functionDeclaration")
                } else {
                    ("Runtime.evaluate", "expression")
                }
            }
        };
        if !key.is_empty() {
            params.set_string(Some(&CefString::from(key)), Some(&CefString::from(source)));
        }
        let id =
            host.execute_dev_tools_method(0, Some(&CefString::from(method)), Some(&mut params));
        if id == 0 {
            return request.finish(Err("JavaScript request was not submitted".into()));
        }
        self.0.requests.borrow_mut().insert(id, request);
        if post_delayed_task(
            ThreadId::UI,
            Some(&mut Expire::new(Rc::downgrade(&self.0), id)),
            timeout,
        ) == 0
            && let Some(request) = self.0.take(id)
        {
            request.finish(Err("Could not start JavaScript deadline".into()));
        }
    }
}

/// CEF `ScriptEngine` adapter bound to one `Browser` and its `CefScripts` state.
#[derive(Clone)]
pub struct CefScriptView {
    browser: Browser,
    scripts: CefScripts,
}

impl ScriptEngine for CefScriptView {
    fn lifecycle(&self) -> &DocumentLifecycle {
        self.scripts.lifecycle()
    }

    fn install_document_start(&self, code: &str, done: impl FnOnce(Outcome) + 'static) {
        self.scripts.install(&self.browser, code, done);
    }

    fn evaluate(&self, code: &str, timeout_ms: i64, done: impl FnOnce(Outcome) + 'static) {
        self.scripts.evaluate(&self.browser, code, timeout_ms, done);
    }

    fn retain_object(&self, source: &str, done: impl FnOnce(Outcome) + 'static) {
        self.scripts.retain_object(&self.browser, source, done);
    }

    fn call_object(&self, object_id: &str, code: &str, done: impl FnOnce(Outcome) + 'static) {
        self.scripts
            .call_object(&self.browser, object_id, code, done);
    }

    fn release_object(&self, object_id: &str, dispose_function: Option<&str>) {
        self.scripts
            .release_object(&self.browser, object_id, dispose_function);
    }
}
