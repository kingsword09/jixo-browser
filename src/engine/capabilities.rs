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
    DevToolsObjectBridge,
    NativeWebMessage,
    ScriptBridge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleOriginStrategy {
    VirtualHttps,
    LoopbackHttps,
    CustomScheme,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileIsolation {
    InProcessMultiProfile,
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

    pub const fn supports_virtual_https_modules(&self) -> bool {
        matches!(self.module_origin, ModuleOriginStrategy::VirtualHttps)
    }

    pub const fn supports_in_process_profiles(&self) -> bool {
        matches!(
            self.profile_isolation,
            ProfileIsolation::InProcessMultiProfile
        )
    }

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
