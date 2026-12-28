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
pub struct IpcCapabilities {
    pub control_message: bool,
    pub transferable_ports: bool,
    pub array_buffer_message: bool,
    pub shared_buffer_to_js: bool,
    pub custom_scheme_stream: bool,
    pub native_handle_transfer: bool,
    pub blob_stream: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcTransport {
    SharedBuffer,
    BlobRef,
    Binary,
    Control,
}

impl IpcCapabilities {
    pub fn select(self, stream: bool, shared_grant: bool) -> Option<IpcTransport> {
        if !self.control_message {
            return None;
        }
        if stream {
            if self.shared_buffer_to_js && shared_grant {
                return Some(IpcTransport::SharedBuffer);
            }
            return self.blob_stream.then_some(IpcTransport::BlobRef);
        }
        Some(if self.array_buffer_message {
            IpcTransport::Binary
        } else {
            IpcTransport::Control
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineCapabilities {
    pub ipc: IpcCapabilities,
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
            ipc: IpcCapabilities {
                control_message: true,
                transferable_ports: false,
                array_buffer_message: true,
                shared_buffer_to_js: false,
                custom_scheme_stream: false,
                native_handle_transfer: false,
                blob_stream: true,
            },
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
    fn ipc_fallback_requires_runtime_support_and_a_grant() {
        let mut caps = EngineCapabilities::cef_desktop().ipc;
        assert_eq!(caps.select(true, true), Some(IpcTransport::BlobRef));
        caps.shared_buffer_to_js = true;
        assert_eq!(caps.select(true, false), Some(IpcTransport::BlobRef));
        assert_eq!(caps.select(true, true), Some(IpcTransport::SharedBuffer));
        caps.blob_stream = false;
        assert_eq!(caps.select(true, false), None);
        caps.array_buffer_message = false;
        assert_eq!(caps.select(false, false), Some(IpcTransport::Control));
        caps.control_message = false;
        assert_eq!(caps.select(false, false), None);
    }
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
