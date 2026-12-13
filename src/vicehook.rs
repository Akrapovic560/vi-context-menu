//! Fonctions exportees par ViceHook.dll, trouvees a l'execution.
#![allow(dead_code)]

use crate::overlay::{self, Draw};
use std::ffi::{c_void, CString};
use windows_sys::Win32::Foundation::{BOOL, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

type Script = unsafe extern "C" fn();

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Entite du jeu (personnage, vehicule) : 16 octets. Tout a zero = aucune.
pub type Entity = [u64; 2];

#[derive(Clone, Copy)]
pub enum Arg {
    I(u64),
    F(f32),
    /// Entite, ou vecteur x,y puis z.
    E([u64; 2]),
}

/// Vecteur passe par valeur a spawnVehicle.
#[repr(C)]
pub struct Vec3([f32; 4]);

#[repr(C)]
#[derive(Default)]
pub struct Pad {
    pub buttons: u16,
    _rest: [u8; 10],
}

pub struct Api {
    pub script_register: unsafe extern "C" fn(*mut c_void, Script),
    pub script_unregister: unsafe extern "C" fn(*mut c_void),
    pub script_wait: unsafe extern "C" fn(u32),
    pub block_input: unsafe extern "C" fn(u32),
    native_init: unsafe extern "C" fn(u64),
    native_push: unsafe extern "C" fn(u64),
    native_call: unsafe extern "C" fn() -> *const u64,
    native_exists: unsafe extern "C" fn(u64) -> BOOL,
    spawn: unsafe extern "C" fn(u64, Vec3, f32, *mut Entity) -> BOOL,
    pad: Option<unsafe extern "C" fn(*mut Pad) -> BOOL>,
}

unsafe fn get<T>(module: HMODULE, name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    let f = GetProcAddress(module, name.as_ptr().cast())?;
    Some(std::mem::transmute_copy(&f))
}

impl Api {
    pub unsafe fn load() -> Option<Self> {
        let m = GetModuleHandleA(b"ViceHook.dll\0".as_ptr());
        if m.is_null() {
            return None;
        }
        Some(Self {
            script_register: get(m, "scriptRegister")?,
            script_unregister: get(m, "scriptUnregister")?,
            script_wait: get(m, "scriptWait")?,
            block_input: get(m, "blockGameInput")?,
            native_init: get(m, "nativeInit")?,
            native_push: get(m, "nativePush64")?,
            native_call: get(m, "nativeCall")?,
            native_exists: get(m, "nativeExists")?,
            spawn: get(m, "spawnVehicle")?,
            pad: get(m, "getPadState"),
        })
    }

    /// Appelle une fonction du jeu (depuis le script uniquement).
    pub unsafe fn call(&self, id: u64, args: &[Arg]) -> [u64; 2] {
        (self.native_init)(id);
        for &arg in args {
            match arg {
                Arg::I(v) => (self.native_push)(v),
                Arg::F(v) => (self.native_push)(v.to_bits() as u64),
                Arg::E(v) => {
                    (self.native_push)(v[0]);
                    (self.native_push)(v[1]);
                }
            }
        }
        let result = (self.native_call)();
        if result.is_null() { [0; 2] } else { [*result, *result.add(1)] }
    }

    pub unsafe fn exists(&self, id: u64) -> bool {
        (self.native_exists)(id) != 0
    }

    /// Cree un vehicule (attend quelques images).
    pub unsafe fn spawn_vehicle(&self, key: u64, at: [f32; 3], heading: f32) -> Option<Entity> {
        let mut out: Entity = [0; 2];
        let ok = (self.spawn)(key, Vec3([at[0], at[1], at[2], 0.0]), heading, &mut out);
        (ok != 0 && out != [0; 2]).then_some(out)
    }

    /// Boutons de la manette (0 sans manette).
    pub unsafe fn pad_buttons(&self) -> u16 {
        let mut pad = Pad::default();
        match self.pad {
            Some(read) if read(&mut pad) != 0 => pad.buttons,
            _ => 0,
        }
    }

    // Le dessin passe par notre propre calque (overlay.rs), plus fluide que celui de ViceHook.
    pub unsafe fn rect(&self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        overlay::push(Draw::Rect { x, y, w, h, color });
    }

    /// Rectangle de selection anime.
    pub unsafe fn bar(&self, id: usize, x: f32, y: f32, w: f32, h: f32, color: u32) {
        overlay::push(Draw::Bar { id, x, y, w, h, color });
    }

    pub unsafe fn text(&self, s: &str, x: f32, y: f32, size: f32, color: u32, align: Align) {
        let text = crate::lang::tr(s).to_string();
        overlay::push(Draw::Text { text, x, y, size, color, align: align as i32 });
    }

    pub unsafe fn arrow(&self, x: f32, y: f32, size: f32, color: u32) {
        overlay::push(Draw::Arrow { x, y, size, color, left: false });
    }

    pub unsafe fn choice(&self, value: &str, x: f32, y: f32, size: f32, color: u32) {
        overlay::push(Draw::Choice { text: crate::lang::tr(value).to_string(), x, y, size, color });
    }
}

/// A game that does nothing, to draw the menu outside of it.
#[cfg(test)]
pub fn offline() -> Api {
    unsafe extern "C" fn register(_: *mut c_void, _: Script) {}
    unsafe extern "C" fn unregister(_: *mut c_void) {}
    unsafe extern "C" fn number(_: u32) {}
    unsafe extern "C" fn cell(_: u64) {}
    unsafe extern "C" fn call() -> *const u64 {
        static ZERO: [u64; 16] = [0; 16];
        ZERO.as_ptr()
    }
    unsafe extern "C" fn exists(_: u64) -> BOOL {
        1
    }
    unsafe extern "C" fn spawn(_: u64, _: Vec3, _: f32, _: *mut Entity) -> BOOL {
        0
    }
    Api { script_register: register, script_unregister: unregister, script_wait: number, block_input: number,
        native_init: cell, native_push: cell, native_call: call, native_exists: exists, spawn, pad: None }
}
