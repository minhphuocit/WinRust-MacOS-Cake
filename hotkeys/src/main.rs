#![cfg_attr(not(test), windows_subsystem = "windows")]

mod stock;

use std::{
    fs::OpenOptions, io::Write, path::{Path, PathBuf},
    process::{Child, Command, Stdio}, ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    thread::JoinHandle,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::{CreateMutexW, GetCurrentThreadId}},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { Search, Run }
impl Action {
    fn from_vk(vk: u32) -> Option<Self> {
        match vk { 0x53 => Some(Self::Search), 0x52 => Some(Self::Run), _ => None }
    }
    fn bit(self) -> u32 { 1 << (self as u32) }
    fn command(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Search => ("rust-search.exe", &["--all-drives"]),
            Self::Run => ("rust-search.exe", &["--run"]),
        }
    }
}
// No channel or launcher thread while idle. The hook only posts a bounded
// request to its own message loop. A transient worker performs process I/O.
const WM_LAUNCH: u32 = WM_APP + 1;
const WM_LAUNCH_DONE: u32 = WM_APP + 2;
static THREAD_ID: AtomicU32 = AtomicU32::new(0);
static REQUEST_POSTED: AtomicBool = AtomicBool::new(false);
fn queue_action(action: Action) -> bool {
    if REQUEST_POSTED.swap(true, Relaxed) { return true; }
    let tid = THREAD_ID.load(Relaxed);
    if tid != 0 && unsafe { PostThreadMessageW(tid, WM_LAUNCH, action as usize, 0) } != 0 {
        true
    } else {
        REQUEST_POSTED.store(false, Relaxed);
        false
    }
}
static HELD: AtomicU32 = AtomicU32::new(0);
// Low-level hook runs on the message-loop thread; no additional polling or timer.
// Bits 0/1: physical left/right Win held. Bit 2: another key participated.
static WIN_STATE: AtomicU32 = AtomicU32::new(0);
fn win_transition(state: u32, vk: u32, down: bool, other_modifier: bool) -> (u32, bool) {
    let bit = match vk { 0x5b => 1, 0x5c => 2, _ => 0 };
    if bit == 0 {
        return (if down && state & 3 != 0 { state | 4 } else { state }, false);
    }
    if down {
        if state & bit != 0 { return (state, false); } // autorepeat
        let chord = state & 3 != 0 || other_modifier;
        return (state | bit | if chord { 4 } else { 0 }, false);
    }
    if state & bit == 0 { return (state, false); } // hook started mid-press
    let suppress = state == bit && !other_modifier;
    let remaining = state & !bit;
    (if remaining & 3 == 0 { 0 } else { remaining | 4 }, suppress)
}

fn log(root: &Path, message: &str) {
    // No keystrokes, input text, window titles or other personal data are logged.
    let path=root.join("cake-hotkeys.log");
    if std::fs::metadata(&path).is_ok_and(|m|m.len()>64*1024){let _=std::fs::remove_file(&path);}
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{message}");
    }
}
fn pressed(vk: u16) -> bool { unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 } }
fn consume_win_release() {
    // Same unassigned VK technique as upstream ReShell, to avoid opening Start.
    // Injected events are ignored by our hook.
    let mut inputs: [INPUT; 2] = unsafe { std::mem::zeroed() };
    for (i, input) in inputs.iter_mut().enumerate() {
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous.ki = KEYBDINPUT { wVk: 0xE8, wScan: 0,
            dwFlags: if i == 1 { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    }
    unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32); }
}
// Queue the menu-mask key and replacement Win key-up in one ordered SendInput batch.
// Forward the physical release if injection fails (e.g. UIPI blocks it).
fn suppress_standalone_win(vk: u32) -> bool {
    let mut inputs: [INPUT; 3] = unsafe { std::mem::zeroed() };
    for (i, input) in inputs.iter_mut().enumerate() {
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous.ki = KEYBDINPUT {
            wVk: if i == 2 { vk as u16 } else { 0xE8 }, wScan: 0,
            dwFlags: match i { 0 => 0, 1 => KEYEVENTF_KEYUP, _ => KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY },
            time: 0, dwExtraInfo: 0,
        };
    }
    unsafe { SendInput(3, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) == 3 }
}
fn matches_modifiers(win: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
    win && !ctrl && !shift && !alt
}
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && l != 0 {
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if k.flags & LLKHF_INJECTED == 0 {
            let msg = w as u32;
            if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP) {
                let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
                let win_key = matches!(k.vkCode, 0x5b | 0x5c);
                let modifier = win_key && (pressed(VK_CONTROL) || pressed(VK_SHIFT) || pressed(VK_MENU));
                let (state, suppress) = win_transition(WIN_STATE.load(Relaxed), k.vkCode, down, modifier);
                WIN_STATE.store(state, Relaxed);
                if suppress && suppress_standalone_win(k.vkCode) { return 1; }
                // A failed injection passes the physical Win release through.
            }
            if let Some(action) = Action::from_vk(k.vkCode) {
                let bit = action.bit();
                let msg = w as u32;
                if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                    // Also swallow matching key-up if Win was released first.
                    if HELD.fetch_and(!bit, Relaxed) & bit != 0 { return 1; }
                } else if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                    if HELD.load(Relaxed) & bit != 0 { return 1; }
                    let win = pressed(VK_LWIN) || pressed(VK_RWIN);
                    let matches = matches_modifiers(win, pressed(VK_CONTROL), pressed(VK_SHIFT), pressed(VK_MENU));
                    if matches {
                        if queue_action(action) {
                            HELD.fetch_or(bit, Relaxed);
                            consume_win_release();
                            return 1;
                        }
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}
// A single child at a time. Switching shortcuts reuses the visible window instead
// of spawning another Search process (including during slow initial startup).
fn launch(root: &Path, action: Action, child: &mut Option<Child>) {
    if let Some(existing) = child.as_mut() {
        match existing.try_wait() {
            Ok(Some(_)) => { *child = None; }
            Ok(None) => {
                let class: Vec<u16> = "CakeToolsSearchRun-v103\0".encode_utf16().collect();
                unsafe {
                    let h = FindWindowW(class.as_ptr(), std::ptr::null());
                    let mut pid = 0;
                    if !h.is_null() { GetWindowThreadProcessId(h, &mut pid); }
                    if pid == existing.id() {
                        let _ = AllowSetForegroundWindow(pid);
                        let _ = PostMessageW(h, WM_APP + 10, if action == Action::Run { 1 } else { 0 }, 0);
                    }
                }
                return;
            }
            Err(e) => { log(root, &format!("Child status: {e}")); return; }
        }
    }
    let (name, args) = action.command();
    let mut cmd = Command::new(root.join(name));
    cmd.args(args).current_dir(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match cmd.spawn() {
        Ok(p) => { unsafe { let _ = AllowSetForegroundWindow(p.id()); } *child = Some(p); }
        Err(e) => log(root, &format!("Launch failed for {name}: {e}. Stop CakeTools to restore stock hotkeys.")),
    }
}
fn run(root: PathBuf) -> Result<(), String> {
    for action in [Action::Search, Action::Run] {
        if !root.join(action.command().0).is_file() { return Err(format!("Missing {}", action.command().0)); }
    }
    let name: Vec<u16> = "Local\\CakeToolsHotkeys-v1\0".encode_utf16().collect();
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let mutex_error = unsafe { GetLastError() };
    if mutex.is_null() { return Err(format!("CreateMutexW error {mutex_error}")); }
    if mutex_error == ERROR_ALREADY_EXISTS { unsafe { CloseHandle(mutex); } return Ok(()); }
    // Only the transient service operation elevates; UI remains unelevated.
    match stock::disable_search() {
        Ok(()) => log(&root, "WSearch: disabled and stopped (or not installed)."),
        Err(e) => {
            log(&root, &format!("WSearch: {e}; hotkeys will continue."));
            let title: Vec<u16> = "CakeTools - Windows Search\0".encode_utf16().collect();
            let message: Vec<u16> = format!("{e}. Win+R and Win+S will still work.\0").encode_utf16().collect();
            unsafe { MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING); }
        }
    }
    // Create the thread message queue before installing the low-level hook.
    let tid = unsafe { GetCurrentThreadId() };
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE); }
    THREAD_ID.store(tid, Relaxed);
    let h = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0) };
    if h.is_null() {
        let err = unsafe { GetLastError() };
        unsafe { CloseHandle(mutex); }
        return Err(format!("SetWindowsHookExW error {err}"));
    }
    log(&root, "RUNNING: Win+S/R; standalone Win suppressed; other shortcuts passed through. Exit helper to restore stock hotkeys; use Restore-Stock.ps1 to restore WSearch.");
    let mut child: Option<Child> = None;
    let mut worker: Option<JoinHandle<Option<Child>>> = None;
    let mut pending: Option<Action> = None;
    let mut generation: usize = 0;
    let result = loop {
        let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if result <= 0 { break result; }
        if msg.hwnd.is_null() && msg.message == WM_LAUNCH {
            REQUEST_POSTED.store(false, Relaxed);
            pending = Some(if msg.wParam == Action::Run as usize { Action::Run } else { Action::Search });
        } else if !(msg.hwnd.is_null() && msg.message == WM_LAUNCH_DONE) {
            unsafe { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
        // Recover on the next message even if a completion post failed. The
        // generation prevents an old completion from joining a newer worker.
        let completed = msg.hwnd.is_null() && msg.message == WM_LAUNCH_DONE && msg.wParam == generation;
        if completed || worker.as_ref().is_some_and(|w| w.is_finished()) {
            if let Some(w) = worker.take() {
                child = w.join().unwrap_or_else(|_| { log(&root, "Launcher thread failed"); None });
            }
        }
        if worker.is_none() {
            if let Some(action) = pending.take() {
                generation = generation.wrapping_add(1);
                let token = generation;
                let worker_root = root.clone();
                let mut previous = child.take();
                match std::thread::Builder::new().name("launcher".into()).stack_size(256*1024).spawn(move || {
                    launch(&worker_root, action, &mut previous);
                    unsafe { let _ = PostThreadMessageW(tid, WM_LAUNCH_DONE, token, 0); }
                    previous
                }) {
                    Ok(w) => worker = Some(w),
                    Err(e) => log(&root, &format!("Cannot start launcher: {e}")),
                }
            }
        }
    };
    unsafe {
        UnhookWindowsHookEx(h);
        CloseHandle(mutex);
    }
    log(&root, "STOPPED: stock hotkeys restored; WSearch remains disabled until restored.");
    if result < 0 { Err("GetMessageW failed".into()) } else { Ok(()) }
}
fn main() {
    let Ok(exe) = std::env::current_exe() else { return; };
    let Some(root) = exe.parent().map(Path::to_path_buf) else { return; };
    if let Err(e) = run(root.clone()) { log(&root, &format!("ERROR: {e}")); std::process::exit(1); }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_two_keys() {
        assert_eq!((0..=255).filter(|v| Action::from_vk(*v).is_some()).count(),2);
        for vk in [0x1b, 0x44, 0x45, 0x49, 0x5b, 0x5c] { assert_eq!(Action::from_vk(vk), None); }
    }
    #[test] fn arguments() {
        assert_eq!(Action::Search.command(),("rust-search.exe", &["--all-drives"][..]));
        assert_eq!(Action::Run.command(),("rust-search.exe", &["--run"][..]));
    }
    #[test] fn modifiers() {
        for m in 0..16 {
            assert_eq!(matches_modifiers(m&1!=0,m&2!=0,m&4!=0,m&8!=0),m==1);
        }
    }
    #[test] fn standalone_win_only() {
        for key in [0x5b, 0x5c] {
            let (s, block) = win_transition(0, key, true, false);
            assert!(!block);
            assert_eq!(win_transition(s, key, true, false), (s, false));
            assert_eq!(win_transition(s, key, false, false), (0, true));
            for other in [0x45, 0x44, 0x53, 0x52, 0x10, 0x4c] {
                let (chord, _) = win_transition(s, other, true, false);
                assert_eq!(win_transition(chord, key, false, false), (0, false));
            }
            let (s, _) = win_transition(0, key, true, true);
            assert_eq!(win_transition(s, key, false, false), (0, false));
        }
        assert_eq!(win_transition(0, 0x5b, false, false), (0, false));
        let (s, _) = win_transition(0, 0x5b, true, false);
        let (s, _) = win_transition(s, 0x5c, true, false);
        let (s, block) = win_transition(s, 0x5b, false, false);
        assert!(!block);
        assert_eq!(win_transition(s, 0x5c, false, false), (0, false));
    }
    #[test] fn distinct_bits() { assert_eq!(Action::Search.bit()|Action::Run.bit(),3); }
}
