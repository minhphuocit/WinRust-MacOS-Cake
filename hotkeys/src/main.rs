#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::{
    fs::OpenOptions, io::Write, path::{Path, PathBuf},
    process::{Command, Stdio}, ptr::null_mut,
    sync::{OnceLock, atomic::{AtomicU32, Ordering::Relaxed}, mpsc::{self, SyncSender}},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { Search, Run, TaskManager }
impl Action {
    fn from_vk(vk: u32) -> Option<Self> {
        match vk { 0x53 => Some(Self::Search), 0x52 => Some(Self::Run), 0x1b => Some(Self::TaskManager), _ => None }
    }
    fn bit(self) -> u32 { 1 << (self as u32) }
    fn command(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Search => ("rust-search.exe", &["--all-drives"]),
            Self::Run => ("rust-search.exe", &["--run"]),
            Self::TaskManager => ("rtaskmgr-win32.exe", &[]),
        }
    }
}
static QUEUE: OnceLock<SyncSender<Action>> = OnceLock::new();
static HELD: AtomicU32 = AtomicU32::new(0);

fn log(root: &Path, message: &str) {
    // No keystrokes, input text, window titles or other personal data are logged.
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(root.join("cake-hotkeys.log")) {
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
fn matches_modifiers(action: Action, win: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
    if action == Action::TaskManager { !win && ctrl && shift && !alt }
    else { win && !ctrl && !shift && !alt }
}
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && l != 0 {
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if k.flags & LLKHF_INJECTED == 0 {
            if let Some(action) = Action::from_vk(k.vkCode) {
                let bit = action.bit();
                let msg = w as u32;
                if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                    // Also swallow matching key-up if Win was released first.
                    if HELD.fetch_and(!bit, Relaxed) & bit != 0 { return 1; }
                } else if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                    if HELD.load(Relaxed) & bit != 0 { return 1; }
                    let win = pressed(VK_LWIN) || pressed(VK_RWIN);
                    let matches = matches_modifiers(action, win, pressed(VK_CONTROL), pressed(VK_SHIFT), pressed(VK_MENU));
                    if matches {
                        if QUEUE.get().is_some_and(|q| q.try_send(action).is_ok()) {
                            HELD.fetch_or(bit, Relaxed);
                            if action!=Action::TaskManager {consume_win_release();}
                            return 1;
                        }
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}
fn launch(root: &Path, action: Action) {
    let (name, args) = action.command();
    let mut cmd = Command::new(root.join(name));
    cmd.args(args).current_dir(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Err(e) = cmd.spawn() { log(root, &format!("Launch failed for {name}: {e}. Stop CakeTools to restore stock hotkeys.")); if action==Action::TaskManager { if let Some(w)=std::env::var_os("SystemRoot") {let _=Command::new(PathBuf::from(w).join(r"System32\Taskmgr.exe")).spawn();} } }
}
fn run(root: PathBuf) -> Result<(), String> {
    for action in [Action::Search, Action::TaskManager] {
        if !root.join(action.command().0).is_file() { return Err(format!("Missing {}", action.command().0)); }
    }
    let name: Vec<u16> = "Local\\CakeToolsHotkeys-v1\0".encode_utf16().collect();
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let mutex_error = unsafe { GetLastError() };
    if mutex.is_null() { return Err(format!("CreateMutexW error {mutex_error}")); }
    if mutex_error == ERROR_ALREADY_EXISTS { unsafe { CloseHandle(mutex); } return Ok(()); }
    let (tx, rx) = mpsc::sync_channel(8);
    QUEUE.set(tx).map_err(|_| "Queue already initialized".to_string())?;
    let worker_root = root.clone();
    std::thread::Builder::new().name("launcher".into()).spawn(move || {
        while let Ok(action) = rx.recv() { launch(&worker_root, action); }
    }).map_err(|e| e.to_string())?;
    let h = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0) };
    if h.is_null() {
        let err = unsafe { GetLastError() };
        unsafe { CloseHandle(mutex); }
        return Err(format!("SetWindowsHookExW error {err}"));
    }
    log(&root, "RUNNING: Win+S/R; Ctrl+Shift+Esc. Use Stop script to restore stock hotkeys.");
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    let result = loop {
        let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if result <= 0 { break result; }
    };
    unsafe {
        UnhookWindowsHookEx(h);
        CloseHandle(mutex);
    }
    log(&root, "STOPPED: stock hotkeys restored.");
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
    #[test] fn only_three_keys() {
        assert_eq!((0..=255).filter(|v| Action::from_vk(*v).is_some()).count(),3);
        assert_eq!(Action::from_vk(0x44),None);
        assert_eq!(Action::from_vk(0x1b),Some(Action::TaskManager));
    }
    #[test] fn arguments() {
        assert_eq!(Action::Search.command(),("rust-search.exe", &["--all-drives"][..]));
        assert_eq!(Action::Run.command(),("rust-search.exe", &["--run"][..]));
        assert_eq!(Action::TaskManager.command().0,"rtaskmgr-win32.exe");
        assert_eq!(Action::from_vk(0x45),None);
        assert_eq!(Action::from_vk(0x49),None);
    }
    #[test] fn modifiers() {
        for a in [Action::Search, Action::Run, Action::TaskManager] {
            for m in 0..16 {
                assert_eq!(matches_modifiers(a,m&1!=0,m&2!=0,m&4!=0,m&8!=0),
                    m == if a==Action::TaskManager {6} else {1});
            }
        }
    }
    #[test] fn distinct_bits() { assert_eq!(Action::Search.bit()|Action::Run.bit()|Action::TaskManager.bit(),7); }
}
