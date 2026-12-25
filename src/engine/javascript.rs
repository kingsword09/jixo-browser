use crate::javascript::{self, Outcome};
use std::{cell::Cell, rc::Rc};

pub const DEFAULT_SCRIPT_TIMEOUT_MS: i64 = 10_000;
pub const ERR_VIEW_CLOSED: &str = "View closed";
pub const ERR_DOCUMENT_REPLACED: &str = "Document replaced";
pub const ERR_EVALUATION_TIMED_OUT: &str = "JavaScript evaluation timed out";
pub const ERR_AGENT_DETACHED: &str = "JavaScript agent detached";

#[derive(Clone, Default, Debug)]
pub struct DocumentLifecycle(Rc<LifecycleState>);

#[derive(Default, Debug)]
struct LifecycleState {
    closed: Cell<bool>,
    document: Cell<u64>,
}

impl DocumentLifecycle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn close(&self) {
        self.0.closed.set(true);
    }

    pub fn is_closed(&self) -> bool {
        self.0.closed.get()
    }

    pub fn new_document(&self) -> u64 {
        let next = self.0.document.get().wrapping_add(1);
        self.0.document.set(next);
        next
    }

    pub fn document(&self) -> Option<u64> {
        (!self.0.closed.get()).then(|| self.0.document.get())
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.document() == Some(generation)
    }
}

pub trait ScriptEngine: Clone + 'static {
    fn lifecycle(&self) -> &DocumentLifecycle;

    fn install_document_start(&self, code: &str, done: impl FnOnce(Outcome) + 'static);

    fn evaluate(&self, code: &str, timeout_ms: i64, done: impl FnOnce(Outcome) + 'static);

    fn retain_object(&self, source: &str, done: impl FnOnce(Outcome) + 'static);

    fn call_object(&self, object_id: &str, code: &str, done: impl FnOnce(Outcome) + 'static);

    fn release_object(&self, object_id: &str, dispose_function: Option<&str>);
}

pub fn object_call_function(code: &str) -> String {
    format!("function() {{ return {}; }}", javascript::expression(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_lifecycle_tracks_generations_and_closure() {
        let lifecycle = DocumentLifecycle::new();
        assert!(!lifecycle.is_closed());
        assert_eq!(lifecycle.document(), Some(0));
        assert!(lifecycle.is_current(0));

        assert_eq!(lifecycle.new_document(), 1);
        assert_eq!(lifecycle.document(), Some(1));
        assert!(!lifecycle.is_current(0));
        assert!(lifecycle.is_current(1));

        lifecycle.close();
        assert!(lifecycle.is_closed());
        assert_eq!(lifecycle.document(), None);
        assert!(!lifecycle.is_current(1));
    }

    #[test]
    fn object_call_function_wraps_expression_contract() {
        let wrapped = object_call_function("this.run({\"op\":\"create\"})");
        assert!(wrapped.starts_with("function() { return (async () => {"));
        assert!(wrapped.contains("this.run({\"op\":\"create\"})"));
        assert!(wrapped.ends_with(")(); }"));
    }
}
