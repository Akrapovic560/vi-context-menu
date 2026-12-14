//! VI Context Menu: hold Ctrl, right click on anything, pick an action.
#![cfg(windows)]

mod context;
mod data;
mod engine;
mod game;
mod info;
mod items;
mod keys;
mod lang;
mod log;
mod natives;
mod overlay;
mod panel;
mod product;
mod rawinput;
mod rob;
mod scroll;
mod settings;
mod trainer;
mod vicehook;
mod weapons;

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::OnceLock;
use trainer::Trainer;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, FreeLibraryAndExitThread};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static API: OnceLock<vicehook::Api> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        unsafe {
            DisableThreadLibraryCalls(module);
            CloseHandle(CreateThread(null(), 0, Some(run), module, 0, null_mut()));
        }
    }
    TRUE
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// VI Mod Menu says when its menu (or noclip) is using the keyboard.
unsafe fn mod_menu_busy() -> bool {
    let name = wide(&format!("Local\\VIModMenu_Busy_{}", GetCurrentProcessId()));
    let event = OpenEventW(0x0010_0000, FALSE, name.as_ptr()); // SYNCHRONIZE
    if event.is_null() {
        return false;
    }
    let busy = WaitForSingleObject(event, 0) == WAIT_OBJECT_0;
    CloseHandle(event);
    busy
}

unsafe extern "system" fn run(module: *mut c_void) -> u32 {
    let name = wide(&format!("Local\\{}_Eject_{}", product::ID, GetCurrentProcessId()));
    let eject = CreateEventW(null(), TRUE, FALSE, name.as_ptr());
    std::panic::set_hook(Box::new(|p| log::write(&format!("panic: {p}"))));

    let Some(api) = vicehook::Api::load() else {
        log::write("ViceHook missing or too old");
        let text = wide("ViceHook.dll is not loaded in the game: the menu cannot work.");
        MessageBoxW(null_mut(), text.as_ptr(), wide(product::NAME).as_ptr(), MB_ICONWARNING | MB_TOPMOST);
        CloseHandle(eject);
        FreeLibraryAndExitThread(module, 0);
    };
    let api = API.get_or_init(|| api);
    log::write("loaded");
    (api.script_register)(module, script);

    // The hooks need a message loop on this thread.
    let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys::hook), module, 0);
    let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(keys::mouse_hook), module, 0);
    rawinput::install();
    overlay::start();
    let mut msg: MSG = std::mem::zeroed();
    while !STOP.load(SeqCst) && MsgWaitForMultipleObjects(1, &eject, FALSE, 100, QS_ALLINPUT) != WAIT_OBJECT_0 {
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {}
    }
    UnhookWindowsHookEx(keyboard);
    UnhookWindowsHookEx(mouse);
    rawinput::remove();
    overlay::stop();

    STOP.store(true, SeqCst);
    for _ in 0..200 {
        if STOPPED.load(SeqCst) {
            break;
        }
        Sleep(10);
    }
    (api.script_unregister)(module);
    Sleep(200);
    CloseHandle(eject);
    FreeLibraryAndExitThread(module, 0)
}

/// Short messages ("Vehicle repaired"), at the top of the screen.
unsafe fn toast(api: &vicehook::Api, t: &Trainer) {
    if let Some((text, at)) = &t.message {
        if at.elapsed().as_secs_f32() < 2.5 {
            api.rect(0.375, 0.04, 0.25, 0.038, 0x0F1117F2);
            api.text(text, 0.5, 0.048, 0.019, items::ACCENTS[t.choice[items::Setting::Accent as usize]].1,
                vicehook::Align::Center);
        }
    }
}

/// Runs on the game's script thread: the only place its functions may be called.
unsafe extern "C" fn script() {
    let Some(api) = API.get() else { return };
    let mut trainer = Trainer::default();
    settings::load(&mut trainer);
    let mut context = context::Context::default();
    let mut settings_panel = panel::Menu::new();
    loop {
        if STOP.load(SeqCst) {
            if !STOPPED.load(SeqCst) {
                settings::save(&trainer);
                trainer.restore(api);
                engine::restore_all(api);
                weapons::clear(api);
                context.release(api);
                STOPPED.store(true, SeqCst);
                log::write("ejected");
            }
        } else {
            trainer.tick(api);
            let busy = mod_menu_busy();
            let typed = keys::KEY.swap(0, SeqCst) as u16;
            if std::mem::take(&mut trainer.open_settings) {
                settings_panel.open = true;
            }
            if settings_panel.key(typed, api, &mut trainer) {
                STOP.store(true, SeqCst);
            }
            settings_panel.open &= !busy;
            keys::OPEN.store(settings_panel.open, SeqCst);
            keys::PANEL_ALLOWED.store(!busy, SeqCst);
            if settings_panel.open {
                (api.block_input)(2); // pad d-pad, A and B
            }
            lang::ENGLISH.store(trainer.choice[items::Setting::Language as usize] == 0, SeqCst);
            keys::CTX_KEY.store(trainer.choice[items::Setting::CtxKey as usize] as u32, SeqCst);
            let speed = items::Setting::CtxSens.value(trainer.choice[items::Setting::CtxSens as usize]);
            keys::CTX_SPEED.store(speed.to_bits(), SeqCst);
            keys::CTX_ENABLED.store(!busy && !settings_panel.open, SeqCst);
            context.frame(api, &mut trainer);
            rob::tick(api, &mut trainer);
            engine::tick(api);
            weapons::tick(api, &mut trainer, keys::context_held());
            if settings_panel.open {
                settings_panel.draw(api, &trainer);
            } else {
                toast(api, &trainer);
            }
            overlay::publish();
            if !keys::context_held() && !settings_panel.open && std::mem::take(&mut trainer.dirty) {
                settings::save(&trainer);
            }
        }
        (api.script_wait)(0);
    }
}
