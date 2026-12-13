//! VODKA lit la souris par "Raw Input", que les crochets Windows ne bloquent pas. On remplace
//! donc ces fonctions dans la table d'importation de ses modules : pendant le menu contextuel,
//! la souris n'envoie plus ni mouvement ni nouveau clic au jeu (les relachements passent).
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};

type GetData = unsafe extern "system" fn(isize, u32, *mut u8, *mut u32, u32) -> u32;
type GetBuffer = unsafe extern "system" fn(*mut u8, *mut u32, u32) -> u32;

static REAL_DATA: AtomicUsize = AtomicUsize::new(0);
static REAL_BUFFER: AtomicUsize = AtomicUsize::new(0);
/// (case modifiee, ancienne valeur, nouvelle valeur)
static PATCHED: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());
static SEEN: AtomicBool = AtomicBool::new(false);

const RID_INPUT: u32 = 0x1000_0003;
/// Relachements des cinq boutons.
const RELEASES: u16 = 0x0002 | 0x0008 | 0x0020 | 0x0080 | 0x0200;

/// Efface un paquet RAWINPUT s'il vient de la souris (decalages x64).
unsafe fn silence(packet: *mut u8) {
    if packet.cast::<u32>().read_unaligned() != 0 || !crate::keys::context_active() {
        return;
    }
    let buttons = packet.add(28).cast::<u16>();
    buttons.write_unaligned(buttons.read_unaligned() & RELEASES);
    packet.add(30).cast::<u16>().write_unaligned(0); // molette
    packet.add(32).cast::<u32>().write_unaligned(0);
    packet.add(36).cast::<u64>().write_unaligned(0); // mouvement x et y
    if !SEEN.swap(true, SeqCst) {
        crate::log::write("souris bloquee par Raw Input");
    }
}

unsafe extern "system" fn data(input: isize, command: u32, out: *mut u8, size: *mut u32, header: u32) -> u32 {
    let real: GetData = std::mem::transmute(REAL_DATA.load(SeqCst));
    let read = real(input, command, out, size, header);
    if command == RID_INPUT && !out.is_null() && read != u32::MAX && read >= 44 {
        silence(out);
    }
    read
}

unsafe extern "system" fn buffer(out: *mut u8, size: *mut u32, header: u32) -> u32 {
    let real: GetBuffer = std::mem::transmute(REAL_BUFFER.load(SeqCst));
    let count = real(out, size, header);
    if !out.is_null() && count != u32::MAX {
        let mut packet = out;
        for _ in 0..count {
            let length = packet.add(4).cast::<u32>().read_unaligned() as usize;
            if length >= 44 {
                silence(packet);
            }
            packet = packet.add((length + 7) & !7);
        }
    }
    count
}

unsafe fn write_slot(slot: usize, value: usize) -> bool {
    let mut old = 0;
    if VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut old) == 0 {
        return false;
    }
    (*(slot as *const AtomicUsize)).store(value, SeqCst);
    VirtualProtect(slot as *const c_void, 8, old, &mut old);
    true
}

/// Remplace, dans la table d'importation d'un module, les adresses de `swaps`.
unsafe fn patch(base: *const u8, swaps: &[(usize, usize)], done: &mut Vec<(usize, usize, usize)>) {
    let word = |at: usize| base.add(at).cast::<u32>().read_unaligned() as usize;
    let optional = word(0x3C) + 24;
    if base.add(optional).cast::<u16>().read_unaligned() != 0x20B {
        return; // pas un module 64 bits
    }
    let mut descriptor = word(optional + 120);
    if descriptor == 0 {
        return;
    }
    while word(descriptor + 12) != 0 {
        let mut slot = base.add(word(descriptor + 16)).cast::<usize>();
        while slot.read() != 0 {
            let value = slot.read();
            if let Some(&(old, new)) = swaps.iter().find(|s| s.0 == value) {
                if write_slot(slot as usize, new) {
                    done.push((slot as usize, old, new));
                }
            }
            slot = slot.add(1);
        }
        descriptor += 20;
    }
}

pub unsafe fn install() {
    let user = GetModuleHandleA(b"user32.dll\0".as_ptr());
    let real = |name: &[u8]| GetProcAddress(user, name.as_ptr()).map_or(0, |f| f as usize);
    REAL_DATA.store(real(b"GetRawInputData\0"), SeqCst);
    REAL_BUFFER.store(real(b"GetRawInputBuffer\0"), SeqCst);
    let swaps = [
        (REAL_DATA.load(SeqCst), data as GetData as usize),
        (REAL_BUFFER.load(SeqCst), buffer as GetBuffer as usize),
    ];
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase();

    let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    if snapshot == INVALID_HANDLE_VALUE {
        return;
    }
    let mut module: MODULEENTRY32W = std::mem::zeroed();
    module.dwSize = size_of_val(&module) as u32;
    let mut done = PATCHED.lock().unwrap();
    let mut more = Module32FirstW(snapshot, &mut module);
    while more != 0 {
        let length = module.szExePath.iter().position(|&c| c == 0).unwrap_or(0);
        let path = String::from_utf16_lossy(&module.szExePath[..length]).to_lowercase();
        // Seuls les modules du jeu et de VODKA, pas ceux de Windows.
        if !path.starts_with(&windows) {
            let before = done.len();
            patch(module.modBaseAddr, &swaps, &mut done);
            if done.len() > before {
                crate::log::write(&format!("lecture souris interceptee : {path}"));
            }
        }
        module = MODULEENTRY32W { dwSize: module.dwSize, ..std::mem::zeroed() };
        more = Module32NextW(snapshot, &mut module);
    }
    CloseHandle(snapshot);
    if done.is_empty() {
        crate::log::write("aucune lecture de souris trouvee a intercepter");
    }
}

/// A appeler avant de decharger la DLL.
pub unsafe fn remove() {
    for (slot, old, new) in PATCHED.lock().unwrap().drain(..) {
        if (*(slot as *const AtomicUsize)).load(SeqCst) == new {
            write_slot(slot, old);
        }
    }
}
