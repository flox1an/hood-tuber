#![allow(unexpected_cfgs)]
use crate::Shared;
use anyhow::Result;
use objc::{
    declare::ClassDecl,
    runtime::{Object, Sel, BOOL, NO, YES},
};
use security_framework::passwords;
use serde_json::json;
use std::{env, fs, path::PathBuf, process::Command, sync::OnceLock, time::Duration};
const SERVICE: &str = "local.hoodie-avatar.obs";
const ACCOUNT: &str = "127.0.0.1";
pub fn read() -> Result<String> {
    Ok(String::from_utf8(passwords::get_generic_password(
        SERVICE, ACCOUNT,
    )?)?)
}
pub fn save(key: &str) -> Result<()> {
    Ok(passwords::set_generic_password(
        SERVICE,
        ACCOUNT,
        key.as_bytes(),
    )?)
}
pub fn forget() -> Result<()> {
    match passwords::delete_generic_password(SERVICE, ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == -25300 => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub fn open(url: &str) {
    let _ = Command::new("/usr/bin/open").arg(url).status();
}
fn launch_path() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap())
        .join("Library/LaunchAgents/local.hoodie-avatar.plist")
}
pub fn startup_enabled() -> bool {
    launch_path().is_file()
}
pub fn autostart(enabled: bool) -> Result<()> {
    let path = launch_path();
    if enabled {
        let exe = env::current_exe()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let mut dict = plist::Dictionary::new();
        dict.insert("Label".into(), "local.hoodie-avatar".into());
        dict.insert(
            "ProgramArguments".into(),
            plist::Value::Array(vec![
                exe.to_string_lossy().to_string().into(),
                "--login".into(),
            ]),
        );
        dict.insert("RunAtLoad".into(), true.into());
        let tmp = path.with_extension("tmp");
        plist::Value::Dictionary(dict).to_file_xml(&tmp)?;
        fs::rename(tmp, path)?;
    } else if path.exists() {
        fs::remove_file(path)?
    }
    Ok(())
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
}
pub async fn typing(a: Shared) {
    let mut active = false;
    let mut enabled = false;
    loop {
        let keys = a.settings.lock().unwrap()["typing"] == "keys";
        // Combined session state, kCGEventKeyDown. No event tap or key data.
        let now =
            keys && (0.0..0.24).contains(&unsafe { CGEventSourceSecondsSinceLastEventType(0, 10) });
        if enabled != keys {
            enabled = keys;
            a.report(json!({"keyState":if keys{"Keyboard activity monitoring active"}else{""}}))
        }
        if active != now {
            active = now;
            a.status.lock().unwrap()["typingActive"] = json!(active);
            a.send("typing", json!(active));
        }
        tokio::time::sleep(Duration::from_millis(if keys { 50 } else { 250 })).await
    }
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}
type Id = *mut Object;
static APP: OnceLock<Shared> = OnceLock::new();
unsafe fn ns(s: &str) -> Id {
    let bytes = std::ffi::CString::new(s).unwrap_or_default();
    msg_send![class!(NSString),stringWithUTF8String:bytes.as_ptr()]
}
extern "C" fn action(_: &Object, _: Sel, item: Id) {
    let a = APP.get().unwrap();
    let tag: isize = unsafe { msg_send![item, tag] };
    let s = a.get();
    let change = match tag {
        1 => {
            open(&a.url("studio"));
            Ok(())
        }
        2 => {
            unsafe {
                let pb: Id = msg_send![class!(NSPasteboard), generalPasteboard];
                let _: isize = msg_send![pb, clearContents];
                let _: BOOL = msg_send![pb,setString:ns(&a.url("avatar")) forType:ns("public.utf8-plain-text")];
            }
            Ok(())
        }
        3 => a.patch(json!({"running":s["running"]!=true}), false),
        4 => a.patch(json!({"voiceEnabled":s["voiceEnabled"]!=true}), false),
        5 => a.patch(json!({"send":s["send"]!=true}), false),
        6 => a.patch(
            json!({"typing":if s["typing"]=="keys"{"off"}else{"keys"},"autoarms":true}),
            false,
        ),
        7 => autostart(!startup_enabled()),
        8 => std::process::exit(0),
        _ => Ok(()),
    };
    a.report(json!({"autostart":startup_enabled(),"menuError":if change.is_err(){"Action failed"}else{""}}))
}
extern "C" fn reopen(_: &Object, _: Sel, _app: Id, _visible: BOOL) -> BOOL {
    open(&APP.get().unwrap().url("studio"));
    YES
}
extern "C" fn build_menu(this: &Object, _: Sel, menu: Id) {
    let a = APP.get().unwrap();
    let st = a.status.lock().unwrap().clone();
    let s = a.get();
    unsafe {
        let _: () = msg_send![menu, removeAllItems];
        let add = |title: &str, tag: isize, check: bool| {
            let item: Id = msg_send![class!(NSMenuItem), alloc];
            let item: Id =
                msg_send![item,initWithTitle:ns(title) action:sel!(choose:) keyEquivalent:ns("")];
            let _: () = msg_send![item,setTarget:this as *const Object as Id];
            let _: () = msg_send![item,setTag:tag];
            if tag == 0 {
                let _: () = msg_send![item,setEnabled:NO];
            }
            if check {
                let _: () = msg_send![item,setState:1isize];
            }
            let _: () = msg_send![menu,addItem:item];
            let _: () = msg_send![item, release];
        };
        let line = || {
            let sep: Id = msg_send![class!(NSMenuItem), separatorItem];
            let _: () = msg_send![menu,addItem:sep];
        };
        add(st["message"].as_str().unwrap_or("Hoodie Avatar"), 0, false);
        add(
            &format!(
                "Avatar views · {}    Light · {}",
                st["avatars"],
                st["light"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("off")
            ),
            0,
            false,
        );
        add(
            &format!(
                "Microphone · {}",
                s["mic"].as_str().filter(|s| !s.is_empty()).unwrap_or("off")
            ),
            0,
            false,
        );
        line();
        add("Open Studio", 1, false);
        add("Copy Avatar URL", 2, false);
        line();
        add("Pause animation", 3, s["running"] == false);
        add("Microphone lip-sync", 4, s["voiceEnabled"] == true);
        add("Send light to OBS", 5, s["send"] == true);
        add("Keyboard activity", 6, s["typing"] == "keys");
        line();
        add("Launch at login", 7, startup_enabled());
        add("Quit Hoodie Avatar", 8, false);
    }
}
pub fn menu(a: Shared, open_studio: bool) {
    let url = a.url("studio");
    let _ = APP.set(a);
    // AppKit runs on the main thread. The application and delegate live for the process lifetime.
    unsafe {
        let _pool: Id = msg_send![class!(NSAutoreleasePool), new];
        let app: Id = msg_send![class!(NSApplication), sharedApplication];
        let _: BOOL = msg_send![app,setActivationPolicy:1isize];
        let mut decl = ClassDecl::new("HoodieController", class!(NSObject)).unwrap();
        decl.add_method(sel!(choose:), action as extern "C" fn(&Object, Sel, Id));
        decl.add_method(
            sel!(menuNeedsUpdate:),
            build_menu as extern "C" fn(&Object, Sel, Id),
        );
        decl.add_method(
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            reopen as extern "C" fn(&Object, Sel, Id, BOOL) -> BOOL,
        );
        let delegate: Id = msg_send![decl.register(), new];
        let _: () = msg_send![app,setDelegate:delegate];
        let bar: Id = msg_send![class!(NSStatusBar), systemStatusBar];
        let item: Id = msg_send![bar,statusItemWithLength:-1.0f64];
        let button: Id = msg_send![item, button];
        let icon: Id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns("eyeglasses") accessibilityDescription:ns("Hoodie Avatar")];
        if icon.is_null() {
            let _: () = msg_send![button,setTitle:ns("HA")];
        } else {
            let _: () = msg_send![button,setImage:icon];
        }
        let _: () = msg_send![button,setToolTip:ns("Hoodie Avatar")];
        let menu: Id = msg_send![class!(NSMenu), new];
        let _: () = msg_send![menu,setAutoenablesItems:NO];
        let _: () = msg_send![menu,setDelegate:delegate];
        build_menu(&*delegate, sel!(menuNeedsUpdate:), menu);
        let _: () = msg_send![item,setMenu:menu];
        if open_studio {
            open(&url)
        }
        let _: () = msg_send![app, run];
    }
}
