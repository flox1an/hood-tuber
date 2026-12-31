//! System-wide shortcuts:
//! - macOS: Carbon (`Ctrl+Option+1..9` for actions, `Ctrl+Option+Shift+1..7` for expressions)
//! - Windows: Win32 `RegisterHotKey` (`Ctrl+Alt+1..9` for actions, `Ctrl+Alt+Shift+1..7` for expressions)

use super::render::Renderer;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use hoodtuber_engine::Expression;

/// Ids from here on are expressions, those below are actions.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const EXPRESSIONS: usize = 100;

/// Action and expression keys use the same digits on every supported desktop.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn shortcuts() -> impl Iterator<Item = (usize, usize)> {
    let actions = (0..9).map(|key| (key, key));
    let moods = (0..Expression::ALL.len().min(9)).map(|key| (key, EXPRESSIONS + key));
    actions.chain(moods)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn play(renderer: &Renderer, id: usize) {
    if id < EXPRESSIONS {
        renderer.action(id);
    } else if let Some(e) = Expression::ALL.get(id - EXPRESSIONS) {
        renderer.set_expression(*e);
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct EventTypeSpec {
        class: u32,
        kind: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct HotKeyId {
        signature: u32,
        id: u32,
    }
    type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            target: *mut c_void,
            handler: Handler,
            count: usize,
            types: *const EventTypeSpec,
            data: *mut c_void,
            out: *mut *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(
            code: u32,
            modifiers: u32,
            id: HotKeyId,
            target: *mut c_void,
            options: u32,
            out: *mut *mut c_void,
        ) -> i32;
        fn GetEventParameter(
            event: *mut c_void,
            name: u32,
            kind: u32,
            actual_kind: *mut u32,
            size: usize,
            actual_size: *mut usize,
            data: *mut c_void,
        ) -> i32;
    }

    const fn four(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    const CONTROL: u32 = 1 << 12;
    const OPTION: u32 = 1 << 11;
    const SHIFT: u32 = 1 << 9;
    /// Virtual key codes of the digits 1..9; they are not consecutive.
    const DIGITS: [u32; 9] = [18, 19, 20, 21, 23, 22, 26, 28, 25];

    extern "C" fn pressed(_: *mut c_void, event: *mut c_void, data: *mut c_void) -> i32 {
        let mut id = HotKeyId {
            signature: 0,
            id: 0,
        };
        // SAFETY: Carbon writes one HotKeyId; `data` is the renderer leaked in `register`.
        unsafe {
            if GetEventParameter(
                event,
                four(b"----"),
                four(b"hkid"),
                std::ptr::null_mut(),
                std::mem::size_of::<HotKeyId>(),
                std::ptr::null_mut(),
                (&mut id as *mut HotKeyId).cast(),
            ) != 0
            {
                return -1;
            }
            play(&*(data as *const Renderer), id.id as usize);
        }
        0
    }

    pub fn register(renderer: Renderer) -> usize {
        let data = Box::into_raw(Box::new(renderer)).cast::<c_void>();
        let spec = EventTypeSpec {
            class: four(b"keyb"),
            kind: 5, // kEventHotKeyPressed
        };
        let mut failed = 0;
        // SAFETY: plain C calls; the handler and its data live as long as the process.
        unsafe {
            let target = GetApplicationEventTarget();
            if InstallEventHandler(target, pressed, 1, &spec, data, std::ptr::null_mut()) != 0 {
                drop(Box::from_raw(data.cast::<Renderer>()));
                return shortcuts().count();
            }
            for (key_index, id) in shortcuts() {
                let code = DIGITS[key_index];
                let modifiers = CONTROL | OPTION | if id >= EXPRESSIONS { SHIFT } else { 0 };
                let mut out = std::ptr::null_mut();
                let key = HotKeyId {
                    signature: four(b"hdie"),
                    id: id as u32,
                };
                if RegisterEventHotKey(code, modifiers, key, target, 0, &mut out) != 0 {
                    failed += 1;
                }
            }
        }
        failed
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::{sync::mpsc, thread};
    use windows::Win32::{
        Foundation::HWND,
        UI::{
            Input::KeyboardAndMouse::{
                RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
            },
            WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
        },
    };

    pub fn register(renderer: Renderer) -> usize {
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::spawn(move || {
            let mut failed = 0usize;
            let base = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            for (key, id) in shortcuts() {
                let vk = 0x31 + key as u32; // '1'..'9'
                let modifiers = if id >= EXPRESSIONS {
                    base | MOD_SHIFT
                } else {
                    base
                };
                if unsafe { RegisterHotKey(HWND::default(), id as i32, modifiers, vk) }.is_err() {
                    failed += 1;
                }
            }
            let _ = ready_tx.send(failed);

            let mut msg = MSG::default();
            while unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.0 > 0 {
                if msg.message == WM_HOTKEY {
                    play(&renderer, msg.wParam.0);
                }
            }
        });
        ready_rx.recv().unwrap_or(0)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::Renderer;
    pub fn register(_renderer: Renderer) -> usize {
        0
    }
}

/// Registers system-wide shortcuts. Returns how many shortcuts another application already holds.
pub fn register(renderer: Renderer) -> usize {
    imp::register(renderer)
}
