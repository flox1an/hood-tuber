#![allow(unexpected_cfgs)]
use super::AvatarOutput;
use anyhow::{anyhow, Result};
use eframe::wgpu;
use foreign_types::ForeignType;
use objc::runtime::{Class, Object, BOOL, YES};
use std::ffi::CString;

#[repr(C)]
#[derive(Copy, Clone)]
struct NSPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NSSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NSRect {
    origin: NSPoint,
    size: NSSize,
}

/// Real macOS Syphon Metal Server using the Syphon.framework bundled inside OBS.app
/// (or inside Hoodie Avatar.app/Contents/Frameworks/ when packaged).
pub struct SyphonOutput {
    pub server_name: String,
    pub server_uuid: String,
    server: *mut Object,
    cmd_queue: *mut Object,
    active: bool,
    last_error: String,
}

// Safety: SyphonOutput is only driven from the main UI thread via &mut (AppKit/Metal).
unsafe impl Send for SyphonOutput {}
unsafe impl Sync for SyphonOutput {}

impl SyphonOutput {
    pub fn new(server_name: impl Into<String>) -> Self {
        Self {
            server_name: server_name.into(),
            server_uuid: String::new(),
            server: std::ptr::null_mut(),
            cmd_queue: std::ptr::null_mut(),
            active: false,
            last_error: String::new(),
        }
    }

    pub fn init(&mut self, device: &wgpu::Device) -> Result<()> {
        self.ensure_server(device)
    }

    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.active && !self.server.is_null()
    }

    #[allow(dead_code)]
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    pub fn has_clients(&self) -> bool {
        if self.server.is_null() {
            return false;
        }
        unsafe {
            let has: BOOL = msg_send![self.server, hasClients];
            has == YES
        }
    }

    fn load_framework() -> Result<&'static Class> {
        if let Some(cls) = Class::get("SyphonMetalServer") {
            return Ok(cls);
        }
        let mut candidates = vec![
            "/Applications/OBS.app/Contents/Frameworks/Syphon.framework".to_owned(),
            "/Library/Frameworks/Syphon.framework".to_owned(),
        ];
        if let Ok(exe) = std::env::current_exe() {
            if let Some(macos_dir) = exe.parent() {
                let bundled = macos_dir.join("../Frameworks/Syphon.framework");
                candidates.insert(0, bundled.to_string_lossy().into_owned());
            }
        }
        for path in candidates {
            if !std::path::Path::new(&path).exists() {
                continue;
            }
            unsafe {
                let cpath = CString::new(path.as_str()).unwrap_or_default();
                let nspath: *mut Object =
                    msg_send![class!(NSString), stringWithUTF8String: cpath.as_ptr()];
                let bundle: *mut Object = msg_send![class!(NSBundle), bundleWithPath: nspath];
                if !bundle.is_null() {
                    let loaded: BOOL = msg_send![bundle, load];
                    if loaded == YES {
                        if let Some(cls) = Class::get("SyphonMetalServer") {
                            return Ok(cls);
                        }
                    }
                }
            }
        }
        Err(anyhow!(
            "Syphon.framework not found (checked app bundle and /Applications/OBS.app)"
        ))
    }

    fn ensure_server(&mut self, device: &wgpu::Device) -> Result<()> {
        if !self.server.is_null() {
            return Ok(());
        }
        let cls = Self::load_framework()?;

        let mut mtl_dev: *mut Object = std::ptr::null_mut();
        unsafe {
            device.as_hal::<wgpu::hal::api::Metal, _, _>(|d| {
                if let Some(hal_dev) = d {
                    mtl_dev = hal_dev.raw_device().lock().as_ptr() as *mut Object;
                }
            });
        }
        if mtl_dev.is_null() {
            return Err(anyhow!("wgpu is not using the Metal backend"));
        }

        unsafe {
            let cname = CString::new(self.server_name.as_str()).unwrap_or_default();
            let ns_name: *mut Object =
                msg_send![class!(NSString), stringWithUTF8String: cname.as_ptr()];
            let alloc: *mut Object = msg_send![cls, alloc];
            let server: *mut Object =
                msg_send![alloc, initWithName: ns_name device: mtl_dev options: std::ptr::null_mut::<Object>()];
            if server.is_null() {
                return Err(anyhow!("SyphonMetalServer init returned nil"));
            }
            let cmd_queue: *mut Object = msg_send![mtl_dev, newCommandQueue];
            if cmd_queue.is_null() {
                let _: () = msg_send![server, stop];
                let _: () = msg_send![server, release];
                return Err(anyhow!("Failed to create Metal command queue for Syphon"));
            }
            self.server = server;
            self.cmd_queue = cmd_queue;
            self.active = true;
            self.last_error.clear();

            // Read SyphonServerDescriptionUUIDKey so OBS can pre-select this exact server.
            let desc: *mut Object = msg_send![server, serverDescription];
            if !desc.is_null() {
                let key_c = CString::new("SyphonServerDescriptionUUIDKey").unwrap_or_default();
                let key_ns: *mut Object =
                    msg_send![class!(NSString), stringWithUTF8String: key_c.as_ptr()];
                let uuid_ns: *mut Object = msg_send![desc, objectForKey: key_ns];
                if !uuid_ns.is_null() {
                    let utf8: *const std::os::raw::c_char = msg_send![uuid_ns, UTF8String];
                    if !utf8.is_null() {
                        self.server_uuid = std::ffi::CStr::from_ptr(utf8)
                            .to_string_lossy()
                            .into_owned();
                    }
                }
            }
        }
        Ok(())
    }
}

impl AvatarOutput for SyphonOutput {
    fn name(&self) -> &'static str {
        "Syphon Metal (macOS)"
    }
    fn start(&mut self) -> Result<()> {
        self.active = true;
        Ok(())
    }
    fn publish(
        &mut self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        texture: &wgpu::Texture,
    ) -> Result<()> {
        if let Err(e) = self.ensure_server(device) {
            self.last_error = e.to_string();
            return Err(e);
        }

        let mut mtl_tex: *mut Object = std::ptr::null_mut();
        unsafe {
            texture.as_hal::<wgpu::hal::api::Metal, _, _>(|t| {
                if let Some(hal_tex) = t {
                    mtl_tex = hal_tex.raw_handle().as_ptr() as *mut Object;
                }
            });
        }
        if mtl_tex.is_null() {
            let e = anyhow!("Failed to access underlying Metal texture");
            self.last_error = e.to_string();
            return Err(e);
        }

        let region = NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: texture.width() as f64,
                height: texture.height() as f64,
            },
        };

        unsafe {
            let pool: *mut Object = msg_send![class!(NSAutoreleasePool), new];
            let cmd_buf: *mut Object = msg_send![self.cmd_queue, commandBuffer];
            if !cmd_buf.is_null() {
                let _: () = msg_send![
                    self.server,
                    publishFrameTexture: mtl_tex
                    onCommandBuffer: cmd_buf
                    imageRegion: region
                    flipped: YES
                ];
                let _: () = msg_send![cmd_buf, commit];
            }
            let _: () = msg_send![pool, drain];
        }
        Ok(())
    }
    fn stop(&mut self) {
        self.active = false;
        unsafe {
            if !self.server.is_null() {
                let _: () = msg_send![self.server, stop];
                let _: () = msg_send![self.server, release];
                self.server = std::ptr::null_mut();
            }
            if !self.cmd_queue.is_null() {
                let _: () = msg_send![self.cmd_queue, release];
                self.cmd_queue = std::ptr::null_mut();
            }
        }
    }
}

impl Drop for SyphonOutput {
    fn drop(&mut self) {
        self.stop();
    }
}
