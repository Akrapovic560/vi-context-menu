//! Only the context key and, while it is held, the mouse are kept from the game.
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static HELD: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];

/// Settings panel open (set by the script), and whether F2 may open it.
pub static OPEN: AtomicBool = AtomicBool::new(false);
pub static PANEL_ALLOWED: AtomicBool = AtomicBool::new(true);
/// Last panel key pressed, read by the script (0 = none).
pub static KEY: AtomicU32 = AtomicU32::new(0);

fn panel_key(vk: u16) -> bool {
    if vk == VK_F2 {
        return PANEL_ALLOWED.load(SeqCst);
    }
    OPEN.load(SeqCst)
        && matches!(vk, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_RETURN | VK_BACK | VK_PRIOR | VK_NEXT)
}

unsafe fn game_in_front() -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
    pid == GetCurrentProcessId()
}

pub unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let vk = (*(lp as *const KBDLLHOOKSTRUCT)).vkCode as u16;
        let held = &HELD[(vk & 0xFF) as usize];
        let pressed = wp as u32 == WM_KEYDOWN || wp as u32 == WM_SYSKEYDOWN;
        if is_context_key(vk) {
            if pressed && CTX_ENABLED.load(SeqCst) && game_in_front() {
                held.store(true, SeqCst);
                hold_context(true);
                return 1;
            }
            if !pressed && held.swap(false, SeqCst) {
                hold_context(false);
                return 1;
            }
        }
        if pressed && panel_key(vk) && game_in_front() {
            // Repeats only count for moving.
            let repeat = held.swap(true, SeqCst);
            if !repeat || matches!(vk, VK_UP | VK_DOWN) {
                KEY.store(vk as u32, SeqCst);
            }
            return 1;
        }
        // Release of a key the game never saw pressed.
        if !pressed && held.swap(false, SeqCst) {
            return 1;
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
}

// ---- menu contextuel : touche maintenue et souris -------------------------------------------------

/// Mis a jour par le script.
pub static CTX_ENABLED: AtomicBool = AtomicBool::new(false);
pub static CTX_KEY: AtomicU32 = AtomicU32::new(0);
pub static CTX_SPEED: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0
static CTX_HELD: AtomicBool = AtomicBool::new(false);
static CURSOR_X: AtomicU32 = AtomicU32::new(0x3F00_0000); // 0.5
static CURSOR_Y: AtomicU32 = AtomicU32::new(0x3F00_0000);
static ASPECT: AtomicU32 = AtomicU32::new(0x3FE3_8E39); // 16/9
static LEFT: AtomicBool = AtomicBool::new(false);
static RIGHT: AtomicBool = AtomicBool::new(false);
static WHEEL: AtomicI32 = AtomicI32::new(0);
/// Boutons dont on a retenu l'appui (gauche, droit, molette).
static BUTTONS: [AtomicBool; 3] = [const { AtomicBool::new(false) }; 3];

pub fn context_held() -> bool {
    CTX_HELD.load(SeqCst) && CTX_ENABLED.load(SeqCst)
}

/// Selection en cours, jeu au premier plan.
pub fn context_active() -> bool {
    context_held() && unsafe { game_in_front() }
}

pub fn cursor() -> (f32, f32) {
    (f32::from_bits(CURSOR_X.load(SeqCst)), f32::from_bits(CURSOR_Y.load(SeqCst)))
}

pub fn aspect() -> f32 {
    f32::from_bits(ASPECT.load(SeqCst))
}

/// Wheel notches since the last picture, positive towards the user (down the list).
pub fn wheel() -> i32 {
    let notches = WHEEL.load(SeqCst) / 120;
    WHEEL.fetch_sub(notches * 120, SeqCst);
    -notches
}

/// Is the left button still down (to drag the scroll bar)?
pub fn left_held() -> bool {
    BUTTONS[0].load(SeqCst)
}

/// (clic gauche, clic droit) depuis la derniere image.
pub fn clicks() -> (bool, bool) {
    (LEFT.swap(false, SeqCst), RIGHT.swap(false, SeqCst))
}

fn hold_context(down: bool) {
    if down && !CTX_HELD.load(SeqCst) {
        CURSOR_X.store(0.5f32.to_bits(), SeqCst);
        CURSOR_Y.store(0.5f32.to_bits(), SeqCst);
        clicks();
        WHEEL.store(0, SeqCst);
    }
    CTX_HELD.store(down, SeqCst);
}

/// Est-ce la touche du menu contextuel ? (0 : Ctrl, 1 : Alt, 2 : molette, geree par la souris)
fn is_context_key(vk: u16) -> bool {
    match CTX_KEY.load(SeqCst) {
        0 => matches!(vk, VK_LCONTROL | VK_RCONTROL),
        1 => vk == VK_LMENU,
        _ => false,
    }
}

unsafe fn move_cursor(to: POINT) {
    let mut now = POINT { x: 0, y: 0 };
    let mut rect: RECT = std::mem::zeroed();
    GetCursorPos(&mut now);
    GetClientRect(GetForegroundWindow(), &mut rect);
    if rect.right <= 0 || rect.bottom <= 0 {
        return;
    }
    let (w, h) = (rect.right as f32, rect.bottom as f32);
    ASPECT.store((w / h).to_bits(), SeqCst);
    let speed = f32::from_bits(CTX_SPEED.load(SeqCst));
    // La souris est retenue : l'ecart avec sa position actuelle est le mouvement demande.
    let step = |value: &AtomicU32, delta: i32, size: f32| {
        let v = f32::from_bits(value.load(SeqCst)) + delta as f32 * speed / size;
        value.store(v.clamp(0.0, 0.998).to_bits(), SeqCst);
    };
    step(&CURSOR_X, to.x - now.x, w);
    step(&CURSOR_Y, to.y - now.y, h);
}

pub unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wp as u32;
        let active = context_held() && game_in_front();
        let button = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => Some(0),
            WM_RBUTTONDOWN | WM_RBUTTONUP => Some(1),
            WM_MBUTTONDOWN | WM_MBUTTONUP => Some(2),
            _ => None,
        };
        let down = matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
        // Molette maintenue : c'est elle qui ouvre.
        if button == Some(2) && CTX_KEY.load(SeqCst) == 2 {
            if down && CTX_ENABLED.load(SeqCst) && game_in_front() {
                BUTTONS[2].store(true, SeqCst);
                hold_context(true);
                return 1;
            }
            if !down && BUTTONS[2].swap(false, SeqCst) {
                hold_context(false);
                return 1;
            }
        }
        if let Some(i) = button {
            if down && active {
                BUTTONS[i].store(true, SeqCst);
                match i {
                    0 => LEFT.store(true, SeqCst),
                    1 => RIGHT.store(true, SeqCst),
                    _ => {}
                }
                return 1;
            }
            if !down && BUTTONS[i].swap(false, SeqCst) {
                return 1;
            }
        } else if active {
            if message == WM_MOUSEMOVE {
                move_cursor((*(lp as *const MSLLHOOKSTRUCT)).pt);
            }
            if message == WM_MOUSEWHEEL {
                let delta = ((*(lp as *const MSLLHOOKSTRUCT)).mouseData >> 16) as i16;
                WHEEL.fetch_add(delta as i32, SeqCst);
            }
            return 1; // le jeu ne voit ni camera ni molette pendant la selection
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
}
