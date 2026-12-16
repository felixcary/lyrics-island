//! Dock / taskbar entry that reaches Settings while the overlays are hidden or click-through.
//! Linux needs no code: the `.desktop` file's Settings action runs `lyrics-island --settings`,
//! which `instance` forwards to the running process (Windows uses the same path via the jump list).

#[cfg(windows)]
use winit::event_loop::EventLoopProxy;

#[cfg(windows)]
use crate::AppEvent;

/// Windows: adds a "Settings" task to the taskbar / Start jump list.
#[cfg(windows)]
pub fn install(_proxy: &EventLoopProxy<AppEvent>) {
    if let Err(e) = unsafe { install_jump_list() } {
        eprintln!("lyrics-island: jump list unavailable: {e}");
    }
}

#[cfg(windows)]
unsafe fn install_jump_list() -> windows::core::Result<()> {
    use std::mem::ManuallyDrop;

    use windows::core::{w, HSTRING};
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, SHStrDupW, ShellLink,
    };
    use windows::core::Interface;

    let exe = std::env::current_exe().map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
    let exe = HSTRING::from(exe.as_os_str());
    // S_FALSE / RPC_E_CHANGED_MODE just mean winit already initialised COM on this thread.
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    link.SetPath(&exe)?;
    link.SetArguments(w!("--settings"))?;
    link.SetIconLocation(&exe, 0)?;
    // PROPVARIANT's Drop runs PropVariantClear, which CoTaskMemFree's a VT_LPWSTR: the string must be COM memory.
    let title = SHStrDupW(w!("Settings"))?;
    let pv = PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_LPWSTR,
                Anonymous: PROPVARIANT_0_0_0 { pwszVal: title },
                ..Default::default()
            }),
        },
    };
    let store: IPropertyStore = link.cast()?;
    store.SetValue(&PKEY_Title, &pv)?;
    store.Commit()?;

    let tasks: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
    tasks.AddObject(&link)?;
    let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
    let mut slots = 0;
    let _removed: IObjectArray = list.BeginList(&mut slots)?;
    list.AddUserTasks(&tasks)?;
    list.CommitList()
}

#[cfg(target_os = "macos")]
pub use mac::{install, set_shown};

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::OnceCell;
    use std::ptr;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    use objc2::{ffi, sel, AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem};
    use objc2_foundation::{NSData, NSString};
    use winit::event_loop::EventLoopProxy;

    use crate::{Action, AppEvent};

    thread_local! {
        static PROXY: OnceCell<EventLoopProxy<AppEvent>> = const { OnceCell::new() };
        static MENU: OnceCell<Retained<NSMenu>> = const { OnceCell::new() };
    }

    /// `-[NSApplicationDelegate applicationDockMenu:]`
    extern "C-unwind" fn dock_menu(_this: &AnyObject, _cmd: Sel, _app: *mut AnyObject) -> *mut NSMenu {
        MENU.with(|m| m.get().map_or(ptr::null_mut(), |m| Retained::as_ptr(m).cast_mut()))
    }

    extern "C-unwind" fn open_settings(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
        PROXY.with(|p| {
            if let Some(p) = p.get() {
                let _ = p.send_event(AppEvent::Action(Action::OpenSettings));
            }
        });
    }

    /// `-[NSApplicationDelegate applicationShouldHandleReopen:hasVisibleWindows:]`: the app was opened again
    /// (Spotlight, Launchpad, Finder, the Dock) while running. Like a second launch on the other systems.
    extern "C-unwind" fn reopen(_this: &AnyObject, _cmd: Sel, _app: *mut AnyObject, _visible: Bool) -> Bool {
        PROXY.with(|p| {
            if let Some(p) = p.get() {
                let _ = p.send_event(AppEvent::Action(Action::ShowIsland));
            }
        });
        Bool::YES
    }

    /// Adds the Dock menu ("Settings…") and icon; the icon only shows while `set_shown(true)`.
    pub fn install(proxy: &EventLoopProxy<AppEvent>) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let app = NSApplication::sharedApplication(mtm);
        // winit owns the delegate class; the Dock asks it for the menu, so graft the two methods onto it.
        let Some(delegate) = app.delegate() else { return };
        let target: &AnyObject = (*delegate).as_ref();
        let cls = target.class() as *const AnyClass as *mut AnyClass;
        type MenuFn = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> *mut NSMenu;
        type ActionFn = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject);
        type ReopenFn = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, Bool) -> Bool;
        // BOOL is `bool` on Apple silicon, `signed char` on Intel.
        #[cfg(target_arch = "aarch64")]
        const REOPEN_TYPES: &std::ffi::CStr = c"B@:@B";
        #[cfg(not(target_arch = "aarch64"))]
        const REOPEN_TYPES: &std::ffi::CStr = c"c@:@c";
        unsafe {
            let menu_imp = std::mem::transmute::<MenuFn, Imp>(dock_menu);
            let open_imp = std::mem::transmute::<ActionFn, Imp>(open_settings);
            let reopen_imp = std::mem::transmute::<ReopenFn, Imp>(reopen);
            ffi::class_addMethod(cls, sel!(applicationDockMenu:), menu_imp, c"@@:@".as_ptr());
            ffi::class_addMethod(cls, sel!(lyricsIslandOpenSettings:), open_imp, c"v@:@".as_ptr());
            let reopen_sel = sel!(applicationShouldHandleReopen:hasVisibleWindows:);
            ffi::class_addMethod(cls, reopen_sel, reopen_imp, REOPEN_TYPES.as_ptr());
        }
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc(),
                &NSString::from_str("Settings…"),
                Some(sel!(lyricsIslandOpenSettings:)),
                &NSString::from_str(""),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        let menu = NSMenu::new(mtm);
        menu.addItem(&item);
        MENU.with(|m| m.set(menu).ok());
        PROXY.with(|p| p.set(proxy.clone()).ok());
        // AppKit caches which optional delegate methods exist when the delegate is assigned.
        app.setDelegate(Some(&delegate));

        // The bundle's .icns covers Finder; this also covers a bare binary run outside the bundle.
        if let Some(img) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(crate::tray::ICON_PNG)) {
            unsafe { app.setApplicationIconImage(Some(&img)) };
        }
    }

    /// Shows the Dock icon (regular app) or hides it (menu-bar accessory).
    pub fn set_shown(shown: bool) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let policy = if shown { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
        NSApplication::sharedApplication(mtm).setActivationPolicy(policy);
    }
}
