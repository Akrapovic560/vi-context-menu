//! Small window: injects the DLL into the game, ejects it, and updates from GitHub releases.
#![windows_subsystem = "windows"]

#[path = "../product.rs"]
mod product;

use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const INJECT: usize = 1;
const EJECT: usize = 2;
const UPDATE: usize = 3;
const VERSION: &str = env!("CARGO_PKG_VERSION");

static STATUS: Mutex<String> = Mutex::new(String::new());
/// What GitHub last said about new versions.
static NEWS: Mutex<News> = Mutex::new(News::Checking);

#[derive(Clone)]
enum News {
    Checking,
    UpToDate,
    Available(String),
    Unknown,
}

impl News {
    fn from(answer: Result<String, String>) -> Self {
        match answer {
            Ok(tag) if numbers(&tag) > numbers(VERSION) => Self::Available(tag),
            Ok(_) => Self::UpToDate,
            Err(_) => Self::Unknown,
        }
    }

    /// The line under the window title.
    fn line(&self) -> String {
        match self {
            Self::Checking => format!("Version {VERSION}  -  checking for updates..."),
            Self::UpToDate => format!("Version {VERSION}  -  up to date"),
            Self::Available(tag) => format!("Version {VERSION}  -  UPDATE AVAILABLE: {tag}"),
            Self::Unknown => format!("Version {VERSION}  -  could not check for updates"),
        }
    }

    fn button(&self) -> String {
        match self {
            Self::Available(tag) => format!("Update to {tag}"),
            _ => "Update".into(),
        }
    }
}
static BUSY: AtomicBool = AtomicBool::new(false);
static mut LABEL: HWND = null_mut();
static mut BUTTONS: [HWND; 3] = [null_mut(); 3];
/// Set by a finished update: start the new launcher and leave.
static RESTART: AtomicBool = AtomicBool::new(false);
/// Present in the environment of a launcher started by an update.
const UPDATED: &str = "LAUNCHER_UPDATED";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn say(text: impl Into<String>) {
    *STATUS.lock().unwrap() = text.into();
}

/// Process to inject into: first argument, or vodka.exe.
fn game() -> Option<u32> {
    let target = std::env::args().nth(1).unwrap_or_else(|| "vodka.exe".into());
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of_val(&e) as u32;
        let mut found = None;
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 && found.is_none() {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(&target) {
                found = Some(e.th32ProcessID);
            }
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        found
    }
}

/// The DLL only works once ViceHook is in the game, which takes a moment after the game starts.
fn hooked(pid: u32) -> bool {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid);
        let mut e: MODULEENTRY32W = std::mem::zeroed();
        e.dwSize = size_of_val(&e) as u32;
        let mut found = false;
        let mut more = Module32FirstW(snap, &mut e);
        while more != 0 && !found {
            let len = e.szModule.iter().position(|&c| c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&e.szModule[..len]).eq_ignore_ascii_case("ViceHook.dll");
            more = Module32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        found
    }
}

fn eject_event(pid: u32) -> Vec<u16> {
    wide(&format!("Local\\{}_Eject_{pid}", product::ID))
}

/// The DLL is running as long as its eject event exists.
fn active(pid: u32) -> bool {
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, eject_event(pid).as_ptr());
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}

fn wait_until(state: impl Fn() -> bool) -> bool {
    (0..100).any(|_| {
        let done = state();
        if !done {
            sleep(Duration::from_millis(100));
        }
        done
    })
}

fn folder() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    exe.parent().map(Path::to_path_buf).ok_or_else(|| "cannot find my folder".into())
}

fn inject(pid: u32) -> Result<(), String> {
    if active(pid) {
        return Ok(());
    }
    if !hooked(pid) {
        return Err("ViceHook is not loaded in the game (yet)".into());
    }
    let dll = folder()?.join(product::DLL);
    if !dll.is_file() {
        return Err(format!("{} must be next to the launcher", product::DLL));
    }
    // Inject a copy, so the original can be updated while the game runs.
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let copy = std::env::temp_dir().join(format!("{}_{stamp}.dll", product::ID));
    std::fs::copy(&dll, &copy).map_err(|e| e.to_string())?;
    let path: Vec<u16> = copy.as_os_str().encode_wide().chain([0]).collect();
    let bytes = path.len() * 2;
    unsafe {
        let process = OpenProcess(
            PROCESS_CREATE_THREAD | PROCESS_QUERY_INFORMATION | PROCESS_VM_OPERATION
                | PROCESS_VM_WRITE | PROCESS_VM_READ,
            0, pid);
        if process.is_null() {
            return Err("access to the game denied".into());
        }
        let remote = VirtualAllocEx(process, null(), bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        let mut ok = !remote.is_null()
            && WriteProcessMemory(process, remote, path.as_ptr().cast(), bytes, null_mut()) != 0;
        if ok {
            let kernel = GetModuleHandleA(b"kernel32.dll\0".as_ptr());
            let load = GetProcAddress(kernel, b"LoadLibraryW\0".as_ptr()).unwrap();
            let start: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 = std::mem::transmute(load);
            let thread = CreateRemoteThread(process, null(), 0, Some(start), remote, 0, null_mut());
            ok = !thread.is_null() && WaitForSingleObject(thread, 15000) == WAIT_OBJECT_0;
            if ok {
                VirtualFreeEx(process, remote, 0, MEM_RELEASE);
            }
            CloseHandle(thread);
        }
        CloseHandle(process);
        (ok && wait_until(|| active(pid))).then_some(())
            .ok_or_else(|| "injection failed".into())
    }
}

fn eject(pid: u32) -> Result<(), String> {
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, eject_event(pid).as_ptr());
        if handle.is_null() {
            return Err("not injected".into());
        }
        SetEvent(handle);
        CloseHandle(handle);
    }
    wait_until(|| !active(pid)).then_some(()).ok_or_else(|| "the game did not answer".into())
}

// ---- updates --------------------------------------------------------------------------------------

/// Runs a Windows tool without a console window and returns what it printed.
fn tool(program: &str, args: &[&str]) -> Result<String, String> {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let out = Command::new(format!("{system}\\System32\\{program}"))
        .args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("{program} failed (no internet, or no release yet?)"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn numbers(version: &str) -> Vec<u32> {
    version.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Tag of the latest release, for example "v1.2.0".
fn latest() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", product::REPO);
    let json = tool("curl.exe", &["-sSfL", "-H", "User-Agent: launcher", &url])?;
    let after = json.split("\"tag_name\"").nth(1).ok_or("unexpected answer from GitHub")?;
    let tag = after.split('"').nth(1).ok_or("unexpected answer from GitHub")?;
    let valid = !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    valid.then(|| tag.to_string()).ok_or_else(|| "unexpected version name".into())
}

fn sha256(file: &Path) -> Result<String, String> {
    let out = tool("certutil.exe", &["-hashfile", &file.to_string_lossy(), "SHA256"])?;
    out.lines().nth(1).map(|l| l.replace(' ', "").to_lowercase()).ok_or_else(|| "cannot hash file".into())
}

/// Downloads the files of a release into `into` as `<name>.new`, checking each against SHA256SUMS.
fn download(tag: &str, into: &Path) -> Result<Vec<&'static str>, String> {
    let base = format!("https://github.com/{}/releases/download/{tag}", product::REPO);
    let sums = tool("curl.exe", &["-sSfL", &format!("{base}/SHA256SUMS")])?;
    let files = vec![product::DLL, product::LAUNCHER];
    for name in &files {
        let target = into.join(format!("{name}.new"));
        tool("curl.exe", &["-sSfL", "-o", &target.to_string_lossy(), &format!("{base}/{name}")])?;
        let expected = sums.lines()
            .find_map(|line| line.split_once("  ").filter(|(_, n)| n.trim() == *name).map(|(h, _)| h.to_lowercase()))
            .ok_or("checksum missing")?;
        if sha256(&target)? != expected {
            let _ = std::fs::remove_file(&target);
            return Err(format!("{name}: checksum does not match, update cancelled"));
        }
    }
    Ok(files)
}

/// A running program cannot be overwritten, but it can be renamed.
fn replace(folder: &Path, name: &str) -> std::io::Result<()> {
    let (current, old, new) = (folder.join(name), folder.join(format!("{name}.old")), folder.join(format!("{name}.new")));
    let _ = std::fs::remove_file(&old);
    if current.exists() {
        std::fs::rename(&current, &old)?;
    }
    std::fs::rename(new, current)
}

fn update() -> Result<String, String> {
    say("Checking for updates...");
    let answer = latest();
    *NEWS.lock().unwrap() = News::from(answer.clone());
    let tag = answer?;
    if numbers(&tag) <= numbers(VERSION) {
        return Ok(format!("Already up to date (v{VERSION})."));
    }
    say(format!("Downloading {tag}..."));
    let folder = folder()?;
    let files = download(&tag, &folder)?;
    let pid = game().filter(|&pid| active(pid));
    if let Some(pid) = pid {
        eject(pid)?;
    }
    for name in files {
        replace(&folder, name).map_err(|e| format!("{name}: {e}"))?;
    }
    if let Some(pid) = pid {
        inject(pid)?;
    }
    RESTART.store(true, SeqCst);
    Ok(format!("Updated to {tag}. Restarting..."))
}

fn installed() -> bool {
    folder().is_ok_and(|f| f.join(product::DLL).is_file())
}

/// The launcher alone is enough: it fetches the menu from the latest release.
fn install() -> Result<String, String> {
    say("Downloading the menu...");
    let tag = latest()?;
    let folder = folder()?;
    for name in download(&tag, &folder)? {
        // The launcher itself is only replaced by a newer one.
        if name == product::LAUNCHER && numbers(&tag) <= numbers(VERSION) {
            let _ = std::fs::remove_file(folder.join(format!("{name}.new")));
            continue;
        }
        replace(&folder, name).map_err(|e| format!("{name}: {e}"))?;
        if name == product::LAUNCHER {
            RESTART.store(true, SeqCst);
        }
    }
    Ok(format!("Installed {tag}."))
}

/// Runs a button without freezing the window.
fn start(command: usize) {
    if BUSY.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let result = match command {
            // Without the menu file, both buttons fetch it.
            INJECT | UPDATE if !installed() => install(),
            UPDATE => update(),
            _ => game().ok_or_else(|| "the game is not running".to_string()).and_then(|pid| match command {
                INJECT => inject(pid).map(|()| match std::env::var_os(UPDATED) {
                    Some(_) => format!("Updated to v{VERSION}. {}", product::READY),
                    None => product::READY.to_string(),
                }),
                _ => eject(pid).map(|()| "Ejected.".to_string()),
            }),
        };
        say(result.unwrap_or_else(|e| format!("Error: {e}")));
        BUSY.store(false, SeqCst);
    });
}

/// Only writes a text that changed, so the window does not flicker.
unsafe fn set_text(window: HWND, text: &str) {
    let text = wide(text);
    let mut shown = [0u16; 512];
    let length = GetWindowTextW(window, shown.as_mut_ptr(), 512) as usize;
    if shown[..length] != text[..text.len() - 1] {
        SetWindowTextW(window, text.as_ptr());
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static WAITING: AtomicBool = AtomicBool::new(true);
    match msg {
        WM_COMMAND => {
            // Installing keeps waiting for the game: it is injected right after.
            if wp & 0xFFFF == EJECT || (wp & 0xFFFF == INJECT && installed()) {
                WAITING.store(false, SeqCst);
            }
            start(wp & 0xFFFF);
        }
        WM_TIMER => {
            if RESTART.swap(false, SeqCst) {
                let restarted = folder().and_then(|f| Command::new(f.join(product::LAUNCHER))
                    .args(std::env::args_os().skip(1)).env(UPDATED, "1").spawn().map_err(|e| e.to_string()));
                match restarted {
                    Ok(_) => {
                        DestroyWindow(hwnd);
                        return 0;
                    }
                    Err(e) => say(format!("Updated. Restart the launcher yourself ({e}).")),
                }
            }
            // Injects by itself as soon as the game shows up.
            let (pid, busy) = (game(), BUSY.load(SeqCst));
            let ready = pid.is_some_and(hooked);
            // A game started again is injected again.
            if pid.is_none() && !WAITING.swap(true, SeqCst) {
                say("Waiting for the game...");
            }
            let installed = installed();
            if installed && ready && !busy && WAITING.load(SeqCst) {
                WAITING.store(false, SeqCst);
                start(INJECT);
            }
            let (pid, busy) = (game(), BUSY.load(SeqCst));
            let injected = pid.is_some_and(active);
            for (button, usable) in BUTTONS.into_iter().zip([!installed || (ready && !injected), injected, true]) {
                EnableWindow(button, (usable && !busy) as i32);
            }
            set_text(BUTTONS[0], if installed { "Inject" } else { "Install" });
            let state = match (pid, injected) {
                _ if !installed => "Menu not installed: click Install",
                (None, _) => "Game: not running",
                (_, true) => "Game: running  -  menu: injected",
                _ if !ready => "Game: running  -  waiting for ViceHook",
                _ => "Game: running  -  menu: not injected",
            };
            let news = NEWS.lock().unwrap().clone();
            set_text(BUTTONS[2], &news.button());
            set_text(LABEL, &format!("{}\n{state}\n{}", news.line(), STATUS.lock().unwrap()));
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

fn main() {
    // Left over by a previous update.
    if let Ok(folder) = folder() {
        for name in [product::DLL, product::LAUNCHER] {
            let _ = std::fs::remove_file(folder.join(format!("{name}.old")));
        }
    }
    // Copies injected by earlier runs; the one still loaded in the game cannot be deleted.
    for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&format!("{}_", product::ID)) && name.ends_with(".dll") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    say("Waiting for the game...");
    // First run with the launcher alone: fetch the menu without being asked.
    if !installed() {
        start(INJECT);
    }
    // Checked at start, then every half hour: the window may stay open for long.
    std::thread::spawn(|| loop {
        let news = News::from(latest());
        *NEWS.lock().unwrap() = news;
        sleep(Duration::from_secs(30 * 60));
    });
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide(product::ID);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hbrBackground: 16 as _, // dialog colour
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let title = wide(&format!("{} v{VERSION}", product::NAME));
        let window = CreateWindowExW(0, class.as_ptr(), title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            CW_USEDEFAULT, CW_USEDEFAULT, 396, 210, null_mut(), null_mut(), instance, null());
        let child = |kind: &str, text: &str, x, y, w, h, id: usize| {
            CreateWindowExW(0, wide(kind).as_ptr(), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE,
                x, y, w, h, window, id as _, instance, null())
        };
        for (i, (text, id)) in [("Inject", INJECT), ("Eject", EJECT), ("Update", UPDATE)].into_iter().enumerate() {
            BUTTONS[i] = child("BUTTON", text, 16 + i as i32 * 120, 16, 110, 34, id);
        }
        LABEL = child("STATIC", "", 16, 66, 350, 96, 0);
        SetTimer(window, 1, 500, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(numbers("v1.10.0") > numbers("1.9.3"));
        assert!(numbers("v1.0.0") <= numbers("1.0.0"));
    }

    #[test]
    fn the_window_says_when_there_is_an_update() {
        let news = News::from(Ok("v99.0.0".into()));
        assert!(news.line().contains("UPDATE AVAILABLE: v99.0.0"));
        assert_eq!(news.button(), "Update to v99.0.0");
        assert!(News::from(Ok(format!("v{VERSION}"))).line().ends_with("up to date"));
        assert!(News::from(Err("offline".into())).line().ends_with("could not check for updates"));
    }

    /// Needs a published release: cargo test --bins -- --ignored
    #[test]
    #[ignore]
    fn downloads_the_latest_release() {
        let into = std::env::temp_dir().join(format!("{}_update_test", product::ID));
        std::fs::create_dir_all(&into).unwrap();
        let tag = latest().unwrap();
        for name in download(&tag, &into).unwrap() {
            replace(&into, name).unwrap();
            assert!(into.join(name).metadata().unwrap().len() > 50_000);
        }
        let _ = std::fs::remove_dir_all(into);
    }
}
