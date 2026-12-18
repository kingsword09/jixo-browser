//! Runtime engine capability descriptors. Higher layers inspect these flags
//! rather than branching on OS or engine names.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineKind {
    Cef,
    WebView2,
    WkWebView,
    AndroidWebView,
    WebKitGtk,
    Mock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagePortTransport {
    /// Document-scoped bridge over JSON/Base64 (current CEF DevTools compatibility path).
    DevToolsObjectBridge,
    /// Native engine WebMessage / MessageChannel transfer.
    NativeWebMessage,
    /// Script bridge over string/JSON replies without transferable port handles.
    ScriptBridge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleOriginStrategy {
    /// Intercept virtual `https://www.<module-id>/` requests natively in the engine.
    VirtualHttps,
    /// Serve module assets through a controlled loopback HTTPS origin.
    LoopbackHttps,
    /// Serve module assets through an engine custom URI scheme.
    CustomScheme,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileIsolation {
    /// Engine supports multiple independent persistent and private storage contexts in-process.
    InProcessMultiProfile,
    /// Engine requires process-level isolation (`setDataDirectorySuffix` or separate process) per profile.
    ProcessPerProfile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedBufferSupport {
    Unsupported,
    NativeOnly,
    JavaScriptArrayBuffer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineCapabilities {
    pub kind: EngineKind,
    pub document_start_scripts: bool,
    pub async_javascript: bool,
    pub message_ports: MessagePortTransport,
    pub binary_message_ports: bool,
    pub module_origin: ModuleOriginStrategy,
    pub profile_isolation: ProfileIsolation,
    pub private_sessions: bool,
    pub download_control: bool,
    pub offscreen_rendering: bool,
    pub shared_buffers: SharedBufferSupport,
}

impl EngineCapabilities {
    /// Desktop CEF baseline used on macOS and Windows hosts.
    pub const fn cef_desktop() -> Self {
        Self {
            kind: EngineKind::Cef,
            document_start_scripts: true,
            async_javascript: true,
            message_ports: MessagePortTransport::DevToolsObjectBridge,
            binary_message_ports: true,
            module_origin: ModuleOriginStrategy::VirtualHttps,
            profile_isolation: ProfileIsolation::InProcessMultiProfile,
            private_sessions: true,
            download_control: true,
            offscreen_rendering: true,
            shared_buffers: SharedBufferSupport::Unsupported,
        }
    }

    /// Whether the engine can serve `https://www.<module-id>/` directly without loopback remapping.
    pub const fn supports_virtual_https_modules(&self) -> bool {
        matches!(self.module_origin, ModuleOriginStrategy::VirtualHttps)
    }

    /// Whether the engine can host multiple isolated profiles inside one process.
    pub const fn supports_in_process_profiles(&self) -> bool {
        matches!(
            self.profile_isolation,
            ProfileIsolation::InProcessMultiProfile
        )
    }

    /// Whether the engine satisfies the Phase 1/3 core DWebView control-plane baseline.
    pub const fn supports_core_dwebview(&self) -> bool {
        self.document_start_scripts && self.async_javascript && self.private_sessions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cef_desktop_baseline_reports_expected_capabilities() {
        let caps = EngineCapabilities::cef_desktop();
        assert_eq!(caps.kind, EngineKind::Cef);
        assert!(caps.supports_core_dwebview());
        assert!(caps.supports_virtual_https_modules());
        assert!(caps.supports_in_process_profiles());
        assert!(caps.binary_message_ports);
        assert!(caps.download_control);
        assert!(caps.offscreen_rendering);
        assert_eq!(caps.shared_buffers, SharedBufferSupport::Unsupported);
    }
}
