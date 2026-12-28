//! Native Windows Spout2 GPU texture sender over D3D11On12 + Spout2 shared memory.
//! Works directly with OBS's `obs-spout2-plugin` (`spout_capture`) with zero C++ SDK dependency.

use super::AvatarOutput;
use anyhow::{anyhow, Result};
use eframe::wgpu;
use std::ffi::CString;
use windows::{
    core::{IUnknown, Interface, PCSTR},
    Win32::{
        Foundation::{
            CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0,
        },
        Graphics::{
            Direct3D::D3D_FEATURE_LEVEL_11_0,
            Direct3D11::{
                ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_RESOURCE_MISC_SHARED,
                D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
            },
            Direct3D11on12::{D3D11On12CreateDevice, ID3D11On12Device, D3D11_RESOURCE_FLAGS},
            Direct3D12::{ID3D12Device, ID3D12Resource, D3D12_RESOURCE_STATE_COMMON},
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIResource,
            },
        },
        System::{
            Memory::{
                CreateFileMappingA, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
                MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
            },
            Threading::{CreateMutexA, ReleaseMutex, WaitForSingleObject},
        },
    },
};

const SPOUT_MAX_SENDERS: usize = 40;
const SPOUT_NAME_LEN: usize = 256;
const SPOUT_NAMES_SIZE: usize = SPOUT_MAX_SENDERS * SPOUT_NAME_LEN;

/// Standard Spout2 280-byte shared texture header (`SpoutSenderNames.h`).
#[repr(C)]
#[derive(Clone, Copy)]
struct SharedTextureInfo {
    share_handle: u32,
    width: u32,
    height: u32,
    format: u32,
    usage: u32,
    description: [u8; SPOUT_NAME_LEN],
    partner_id: u32,
}

const _: () = assert!(std::mem::size_of::<SharedTextureInfo>() == 280);

struct SharedMap {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    size: usize,
}

impl SharedMap {
    fn open(name: &str, size: usize) -> Result<Self> {
        let cname = CString::new(name)?;
        unsafe {
            let handle = CreateFileMappingA(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size as u32,
                PCSTR(cname.as_ptr().cast()),
            )?;
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, size);
            if view.Value.is_null() {
                let _ = CloseHandle(handle);
                return Err(anyhow!("MapViewOfFile failed for {name}"));
            }
            Ok(Self { handle, view, size })
        }
    }

    fn as_bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.view.Value.cast::<u8>(), self.size) }
    }
}

impl Drop for SharedMap {
    fn drop(&mut self) {
        unsafe {
            if !self.view.Value.is_null() {
                let _ = UnmapViewOfFile(self.view);
            }
            if !self.handle.is_invalid() {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

struct NamedMutex(HANDLE);

impl NamedMutex {
    fn open(name: &str) -> Result<Self> {
        let cname = CString::new(name)?;
        unsafe {
            let handle = CreateMutexA(None, false, PCSTR(cname.as_ptr().cast()))?;
            Ok(Self(handle))
        }
    }

    fn lock(&self, timeout_ms: u32) -> bool {
        unsafe {
            let wait = WaitForSingleObject(self.0, timeout_ms);
            wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED
        }
    }

    fn unlock(&self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
        }
    }
}

impl Drop for NamedMutex {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_invalid() {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub struct SpoutOutput {
    pub sender_name: String,
    active: bool,
    last_error: String,
    d3d11_device: Option<ID3D11Device>,
    d3d11_ctx: Option<ID3D11DeviceContext>,
    d3d11_on_12: Option<ID3D11On12Device>,
    shared_tex: Option<ID3D11Texture2D>,
    shared_res: Option<ID3D11Resource>,
    shared_size: (u32, u32),
    wrapped_src_ptr: usize,
    wrapped_src: Option<ID3D11Resource>,
    sender_map: Option<SharedMap>,
    access_mutex: Option<NamedMutex>,
    registered: bool,
}

// Safety: SpoutOutput is only driven from the render thread via &mut.
unsafe impl Send for SpoutOutput {}
unsafe impl Sync for SpoutOutput {}

impl SpoutOutput {
    pub fn new(sender_name: impl Into<String>) -> Self {
        Self {
            sender_name: sender_name.into(),
            active: false,
            last_error: String::new(),
            d3d11_device: None,
            d3d11_ctx: None,
            d3d11_on_12: None,
            shared_tex: None,
            shared_res: None,
            shared_size: (0, 0),
            wrapped_src_ptr: 0,
            wrapped_src: None,
            sender_map: None,
            access_mutex: None,
            registered: false,
        }
    }

    pub fn init(&mut self, device: &wgpu::Device) -> Result<()> {
        self.ensure_device(device)
    }

    pub fn has_clients(&self) -> bool {
        self.active && self.registered
    }

    #[allow(dead_code)]
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    fn ensure_device(&mut self, device: &wgpu::Device) -> Result<()> {
        if self.d3d11_on_12.is_some() {
            return Ok(());
        }

        let mut d3d12_dev: Option<ID3D12Device> = None;
        let mut d3d12_queue: Option<IUnknown> = None;
        unsafe {
            device.as_hal::<wgpu::hal::api::Dx12, _, _>(|d| {
                if let Some(hal_dev) = d {
                    d3d12_dev = Some(hal_dev.raw_device().clone());
                    d3d12_queue = hal_dev.raw_queue().cast::<IUnknown>().ok();
                }
            });
        }
        let d3d12_dev = d3d12_dev
            .ok_or_else(|| anyhow!("wgpu is not using the DirectX 12 backend for Spout2"))?;
        let d3d12_queue = d3d12_queue
            .ok_or_else(|| anyhow!("Failed to access DirectX 12 command queue for Spout2"))?;

        let d3d12_dev_unk: IUnknown = d3d12_dev.cast()?;
        let levels = [D3D_FEATURE_LEVEL_11_0];
        let queues = [Some(d3d12_queue)];
        let mut d3d11_dev: Option<ID3D11Device> = None;
        let mut d3d11_ctx: Option<ID3D11DeviceContext> = None;
        unsafe {
            D3D11On12CreateDevice(
                &d3d12_dev_unk,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT.0,
                Some(&levels),
                Some(&queues),
                0,
                Some(&mut d3d11_dev),
                Some(&mut d3d11_ctx),
                None,
            )?;
        }
        let d3d11_dev = d3d11_dev.ok_or_else(|| anyhow!("D3D11On12CreateDevice returned null"))?;
        let d3d11_ctx = d3d11_ctx.ok_or_else(|| anyhow!("D3D11 immediate context was null"))?;
        let d3d11_on_12: ID3D11On12Device = d3d11_dev.cast()?;

        let mutex_name = format!("{}_SpoutAccessMutex", self.sender_name);
        self.access_mutex = Some(NamedMutex::open(&mutex_name)?);
        self.d3d11_device = Some(d3d11_dev);
        self.d3d11_ctx = Some(d3d11_ctx);
        self.d3d11_on_12 = Some(d3d11_on_12);
        self.active = true;
        self.last_error.clear();
        Ok(())
    }

    fn ensure_shared_texture(&mut self, width: u32, height: u32) -> Result<()> {
        if self.shared_tex.is_some() && self.shared_size == (width, height) {
            return Ok(());
        }
        let d3d11 = self
            .d3d11_device
            .as_ref()
            .ok_or_else(|| anyhow!("D3D11 device not initialized"))?;

        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        unsafe {
            d3d11.CreateTexture2D(&desc, None, Some(&mut tex))?;
        }
        let tex = tex.ok_or_else(|| anyhow!("CreateTexture2D returned null"))?;
        let shared_res: ID3D11Resource = tex.cast()?;
        let dxgi: IDXGIResource = tex.cast()?;
        let share_handle = unsafe { dxgi.GetSharedHandle()? };

        let mut info = SharedTextureInfo {
            share_handle: share_handle.0 as usize as u32,
            width,
            height,
            format: DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            usage: 0,
            description: [0; SPOUT_NAME_LEN],
            partner_id: std::process::id(),
        };
        let name_bytes = self.sender_name.as_bytes();
        let copy_len = name_bytes.len().min(SPOUT_NAME_LEN - 1);
        info.description[..copy_len].copy_from_slice(&name_bytes[..copy_len]);

        let mut sender_map = match self.sender_map.take() {
            Some(m) => m,
            None => SharedMap::open(&self.sender_name, std::mem::size_of::<SharedTextureInfo>())?,
        };
        let info_bytes = unsafe {
            std::slice::from_raw_parts(
                (&info as *const SharedTextureInfo).cast::<u8>(),
                std::mem::size_of::<SharedTextureInfo>(),
            )
        };
        sender_map.as_bytes_mut().copy_from_slice(info_bytes);

        self.shared_tex = Some(tex);
        self.shared_res = Some(shared_res);
        self.shared_size = (width, height);
        self.sender_map = Some(sender_map);

        if !self.registered {
            self.register_sender_name()?;
            self.registered = true;
        }
        Ok(())
    }

    fn register_sender_name(&self) -> Result<()> {
        let mutex = NamedMutex::open("SpoutSenderNames_mutex")?;
        if mutex.lock(200) {
            if let Ok(mut names_map) = SharedMap::open("SpoutSenderNames", SPOUT_NAMES_SIZE) {
                let buf = names_map.as_bytes_mut();
                let target = self.sender_name.as_bytes();
                let len = target.len().min(SPOUT_NAME_LEN - 1);
                let mut found = false;
                let mut free_slot = None;
                for slot in 0..SPOUT_MAX_SENDERS {
                    let slice = &buf[slot * SPOUT_NAME_LEN..(slot + 1) * SPOUT_NAME_LEN];
                    if slice[0] == 0 {
                        if free_slot.is_none() {
                            free_slot = Some(slot);
                        }
                    } else if slice.starts_with(&target[..len]) && slice[len] == 0 {
                        found = true;
                        break;
                    }
                }
                if !found {
                    if let Some(slot) = free_slot {
                        let slice = &mut buf[slot * SPOUT_NAME_LEN..(slot + 1) * SPOUT_NAME_LEN];
                        slice.fill(0);
                        slice[..len].copy_from_slice(&target[..len]);
                    }
                }
            }
            if let Ok(mut active_map) = SharedMap::open("ActiveSenderName", SPOUT_NAME_LEN) {
                let slice = active_map.as_bytes_mut();
                let target = self.sender_name.as_bytes();
                let len = target.len().min(SPOUT_NAME_LEN - 1);
                slice.fill(0);
                slice[..len].copy_from_slice(&target[..len]);
            }
            mutex.unlock();
        }
        Ok(())
    }

    fn unregister_sender_name(&self) {
        if let Ok(mutex) = NamedMutex::open("SpoutSenderNames_mutex") {
            if mutex.lock(200) {
                if let Ok(mut names_map) = SharedMap::open("SpoutSenderNames", SPOUT_NAMES_SIZE) {
                    let buf = names_map.as_bytes_mut();
                    let target = self.sender_name.as_bytes();
                    let len = target.len().min(SPOUT_NAME_LEN - 1);
                    for slot in 0..SPOUT_MAX_SENDERS {
                        let slice = &mut buf[slot * SPOUT_NAME_LEN..(slot + 1) * SPOUT_NAME_LEN];
                        if slice.starts_with(&target[..len]) && slice[len] == 0 {
                            slice.fill(0);
                            break;
                        }
                    }
                }
                mutex.unlock();
            }
        }
    }

    fn ensure_wrapped_source(&mut self, texture: &wgpu::Texture) -> Result<()> {
        let mut d3d12_res: Option<ID3D12Resource> = None;
        unsafe {
            texture.as_hal::<wgpu::hal::api::Dx12, _, _>(|t| {
                if let Some(hal_tex) = t {
                    d3d12_res = Some(hal_tex.raw_resource().clone());
                }
            });
        }
        let d3d12_res =
            d3d12_res.ok_or_else(|| anyhow!("Failed to access underlying DirectX 12 texture"))?;
        let ptr = d3d12_res.as_raw() as usize;
        if self.wrapped_src.is_some() && self.wrapped_src_ptr == ptr {
            return Ok(());
        }
        let d3d11_on_12 = self
            .d3d11_on_12
            .as_ref()
            .ok_or_else(|| anyhow!("D3D11On12 device not initialized"))?;
        let flags11 = D3D11_RESOURCE_FLAGS {
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let d3d12_res_unk: IUnknown = d3d12_res.cast()?;
        let mut wrapped: Option<ID3D11Resource> = None;
        unsafe {
            d3d11_on_12.CreateWrappedResource(
                &d3d12_res_unk,
                &flags11,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_COMMON,
                &mut wrapped,
            )?;
        }
        self.wrapped_src = wrapped;
        self.wrapped_src_ptr = ptr;
        Ok(())
    }
}

impl AvatarOutput for SpoutOutput {
    fn name(&self) -> &'static str {
        "Spout2 (Windows)"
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
        if let Err(e) = self.ensure_device(device) {
            self.last_error = e.to_string();
            return Err(e);
        }
        if let Err(e) = self.ensure_shared_texture(texture.width(), texture.height()) {
            self.last_error = e.to_string();
            return Err(e);
        }
        if let Err(e) = self.ensure_wrapped_source(texture) {
            self.last_error = e.to_string();
            return Err(e);
        }

        let (Some(d3d11_on_12), Some(d3d11_ctx), Some(shared_res), Some(wrapped), Some(mutex)) = (
            self.d3d11_on_12.as_ref(),
            self.d3d11_ctx.as_ref(),
            self.shared_res.as_ref(),
            self.wrapped_src.as_ref(),
            self.access_mutex.as_ref(),
        ) else {
            return Ok(());
        };

        if mutex.lock(67) {
            unsafe {
                let wrapped_slice = [Some(wrapped.clone())];
                d3d11_on_12.AcquireWrappedResources(&wrapped_slice);
                d3d11_ctx.CopyResource(shared_res, wrapped);
                d3d11_on_12.ReleaseWrappedResources(&wrapped_slice);
                d3d11_ctx.Flush();
            }
            mutex.unlock();
        }
        Ok(())
    }
    fn stop(&mut self) {
        self.active = false;
        if self.registered {
            self.unregister_sender_name();
            self.registered = false;
        }
        self.wrapped_src = None;
        self.wrapped_src_ptr = 0;
        self.shared_res = None;
        self.shared_tex = None;
        self.sender_map = None;
        self.access_mutex = None;
        self.d3d11_on_12 = None;
        self.d3d11_ctx = None;
        self.d3d11_device = None;
    }
}

impl Drop for SpoutOutput {
    fn drop(&mut self) {
        self.stop();
    }
}
