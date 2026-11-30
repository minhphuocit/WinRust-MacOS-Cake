// Standalone search card; bounded local index, no service.
// Type to search, Up/Down (or mouse) to pick, Enter to open, Ctrl+Enter to show in Explorer, Esc to close.
// Optional --hotkey only; no startup registration.
//
// Everything is drawn by hand into one back buffer (GDI+ for the anti-aliased shapes, GDI for ClearType
// text), so the window can animate: fade + slide on show, a selection highlight that glides between
// rows, and a height that eases as results come and go.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![allow(unsafe_op_in_unsafe_fn)]
mod run;
mod edit;
mod clipboard;
mod local_index;
mod mft_index;
mod settings_catalog;
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::*,
        GdiPlus::{
            FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath,
            GdipSetSmoothingMode, GdiplusStartup, GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpSolidFill, SmoothingModeAntiAlias,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::{
            SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
            ShellExecuteW,
        },
        WindowsAndMessaging::*,
    },
};

type Rgb = (u8, u8, u8);
// Colours of the WinRust style the topbar gear picks (normal, terminal, dock, tiling): the same palette as the bar.
use winrust_common::style::{pal, style, ui_face};
fn cr(c: u32) -> Rgb {
    (c as u8, (c >> 8) as u8, (c >> 16) as u8)
}
fn mixc(a: u32, b: u32, t: f32) -> u32 {
    let ch = |sh: u32| (((a >> sh) & 255) as f32 + ((((b >> sh) & 255) as f32) - ((a >> sh) & 255) as f32) * t) as u32;
    ch(0) | ch(8) << 8 | ch(16) << 16
}
fn c_bg() -> Rgb {
    cr(pal().bg)
}
fn c_border() -> Rgb {
    cr(pal().line)
}
fn c_sel() -> Rgb {
    cr(pal().active)
}
fn c_accent() -> Rgb {
    cr(pal().accent)
}
fn c_text() -> Rgb {
    cr(pal().text)
}
fn c_dim() -> Rgb {
    cr(pal().dim)
}
fn c_faint() -> Rgb {
    cr(mixc(pal().dim, pal().bg, 0.4))
}
fn c_menu_bg() -> Rgb {
    cr(mixc(pal().bg, pal().line, 0.5))
}
fn c_menu_hot() -> Rgb {
    cr(pal().active)
}

// logical pixels; multiplied by the screen scale when used
const W: i32 = 680;
const INPUT_H: i32 = 64;
const ROW_H: i32 = 52;
const PAD: i32 = 8;
const FOOT_H: i32 = 34;
const MAX_ROWS: usize = 7;
const RADIUS: i32 = 14;

const T_DEBOUNCE: usize = 1;
const T_ANIM: usize = 2;
const T_CARET: usize = 3;

const F_INPUT: usize = 0;
const F_NAME: usize = 1;
const F_PATH: usize = 2;
const F_ICON: usize = 3;
const F_HINT: usize = 4;

#[derive(Default)]
struct St {
    scale: f32,
    round_with_region: bool, // DWM could not round the corners (Windows 10): clip with a region instead
    fonts: [isize; 5],
    edit: edit::Editor,
    results: Vec<String>,
    top: usize, // first visible result
    sel: usize,
    sel_f: f32, // animated selection row, relative to `top`
    height: f32,
    th: f32, // target height
    alpha: f32,
    ta: f32, // target alpha
    slide: f32,
    x: i32,
    y: i32,
    last: Option<Instant>,
    caret: bool,
    mouse: (i32, i32),
    icons: HashMap<String, isize>,
    rename: Option<String>, // full path being renamed in the input box
    saved: Vec<u16>,        // the search text to restore when the rename ends
    busy: bool,             // a dialog is up: losing focus must not close the card
    menu: Option<MenuSt>,
    run: bool,              // Run mode (Win+R through the topbar): rows are commands, Enter starts the selected one
    run_src: Vec<run::Src>, // where each row of `results` comes from, in Run mode
    programs: Vec<String>,  // what Run can start by name (PATH, App Paths): read when Run mode opens
}
thread_local!(static ST: RefCell<St> = RefCell::new(St::default()));

// Keep borrows short: window messages re-enter the proc, so never call Win32 from inside `f`.
fn st<R>(f: impl FnOnce(&mut St) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn rgb(c: Rgb) -> u32 {
    c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16
}
fn argb(c: Rgb) -> u32 {
    0xff00_0000 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}

/// Asks every drive's service, in drive order; a drive whose service is down or busy is skipped.


fn is_app(path: &str) -> bool {
    let l = path.to_lowercase();
    l.ends_with(".lnk") && l.contains("\\start menu\\programs\\")
}

/// (title, subtitle) for a result row.
fn labels(path: &str) -> (String, String) {
    use winrust_common::t;
    if let Some(title) = settings_catalog::title(path) { return (title.into(), "Settings".into()); }
    let (dir, file) = path.rsplit_once('\\').unwrap_or(("", path));
    if is_app(path) {
        (
            file.trim_end_matches(".lnk").trim_end_matches(".LNK").to_string(),
            t!("Приложение", "Application", ja: "アプリケーション", pt: "Aplicativo", zh: "应用").into(),
        )
    } else {
        (file.to_string(), dir.to_string())
    }
}

/// (title, subtitle) for a Run mode row.
fn run_labels(line: &str, src: Option<run::Src>) -> (String, String) {
    use winrust_common::t;
    let desc = |i: usize| {
        t!(run::KNOWN[i].1, run::KNOWN[i].2, ja: run::KNOWN[i].3, pt: run::KNOWN[i].4, zh: run::KNOWN[i].5)
    };
    let known = run::describe(line).map(desc); // a typed or recent command we know gets its description too
    match src {
        Some(run::Src::Typed) => (line.to_string(), known.unwrap_or(t!("Выполнить", "Run", ja: "実行", pt: "Executar", zh: "运行")).into()),
        Some(run::Src::Folder) => {
            let (dir, name) = line.trim_end_matches('\\').rsplit_once('\\').unwrap_or(("", line));
            (format!("{name}{}", if line.ends_with('\\') { "\\" } else { "" }), dir.to_string())
        }
        Some(run::Src::Known(i)) => (line.to_string(), desc(i).into()),
        Some(run::Src::Program) => (line.to_string(), t!("Программа", "Program", ja: "プログラム", pt: "Programa", zh: "程序").into()),
        _ => (line.to_string(), known.map_or(t!("Недавнее", "Recent", ja: "最近", pt: "Recentes", zh: "最近").into(), |d| format!("{}  \u{00B7}  {d}", t!("Недавнее", "Recent", ja: "最近", pt: "Recentes", zh: "最近")))),
    }
}

fn target_height(s: &St) -> f32 {
    let p = |v: i32| v as f32 * s.scale;
    let rows = s.results.len().min(MAX_ROWS).max(1) as i32;
    let base = if s.edit.text.is_empty() && s.results.is_empty() { p(INPUT_H) } else { p(INPUT_H + PAD + rows * ROW_H + if s.results.is_empty() { PAD } else { FOOT_H }) };
    if let Some(menu) = &s.menu {
        base.max(p(INPUT_H + PAD + MENU_PAD * 2 + menu_labels(&menu.path).len() as i32 * MENU_ITEM_H + 6))
    } else {
        base
    }
}

unsafe fn start_anim(h: HWND) {
    SetTimer(h, T_ANIM, 15, None);
}

unsafe fn show(h: HWND, run: bool) {
    QUERY_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    KillTimer(h, T_DEBOUNCE);
    if run {
        let p = run::programs(); // a few thousand names, ~10 ms: fresh on every open, so new installs show up
        st(|s| s.programs = p);
    }
    let (x, y) = {
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let w = st(|s| (W as f32 * s.scale) as i32);
        (mi.rcWork.left + (mi.rcWork.right - mi.rcWork.left - w) / 2, mi.rcWork.top + (mi.rcWork.bottom - mi.rcWork.top) / 5)
    };
    st(|s| {
        s.edit.reset(&[]);
        s.run = run;
        // Run mode opens on the recent history; search starts empty
        (s.results, s.run_src) = if run { run::suggest("", &run::history(), &[]).into_iter().unzip() } else { (vec![], vec![]) };
        (s.rename, s.menu) = (None, None);
        (s.top, s.sel, s.sel_f, s.caret) = (0, 0, 0.0, true);
        s.th = target_height(s);
        (s.height, s.alpha, s.ta, s.slide, s.x, s.y, s.last) = (s.th, 0.0, 1.0, 16.0 * s.scale, x, y, None);
    });
    let (w, hgt, slide) = st(|s| ((W as f32 * s.scale) as i32, s.height as i32, s.slide as i32));
    SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA);
    SetWindowPos(h, HWND_TOPMOST, x, y + slide, w, hgt, SWP_SHOWWINDOW);
    SetForegroundWindow(h);
    SetTimer(h, T_CARET, 530, None);
    start_anim(h);
}

static RESIDENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
unsafe fn hide(h: HWND) {
    QUERY_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    KillTimer(h, T_DEBOUNCE);
    st(|s| s.ta = 0.0);
    start_anim(h);
}

fn ease(v: &mut f32, target: f32, k: f32, eps: f32, moving: &mut bool) {
    *v += (target - *v) * k;
    if (*v - target).abs() < eps {
        *v = target;
    } else {
        *moving = true;
    }
}

unsafe fn step(h: HWND) {
    let (alpha, x, y, w, hgt, moving, gone, region) = st(|s| {
        let now = Instant::now();
        let dt = s.last.map_or(0.016, |l| (now - l).as_secs_f32()).min(0.05);
        s.last = Some(now);
        let (k, ks) = (1.0 - (-dt * 20.0).exp(), 1.0 - (-dt * 32.0).exp());
        let mut moving = false;
        let want_row = (s.sel - s.top) as f32;
        ease(&mut s.alpha, s.ta, k, 0.004, &mut moving);
        ease(&mut s.height, s.th, k, 0.6, &mut moving);
        ease(&mut s.slide, 0.0, k, 0.6, &mut moving);
        ease(&mut s.sel_f, want_row, ks, 0.01, &mut moving);
        let gone = s.ta == 0.0 && s.alpha == 0.0;
        (s.alpha, s.x, s.y + s.slide as i32, (W as f32 * s.scale) as i32, s.height.round() as i32, moving, gone, s.round_with_region)
    });
    SetLayeredWindowAttributes(h, 0, (alpha * 255.0).round() as u8, LWA_ALPHA);
    // no z-order change: show() put the card on top, and raising it every frame covered the IME candidate list (#138)
    SetWindowPos(h, null_mut(), x, y, w, hgt, SWP_NOACTIVATE | SWP_NOZORDER);
    if region {
        let r = (RADIUS as f32 * st(|s| s.scale)) as i32 * 2;
        SetWindowRgn(h, CreateRoundRectRgn(0, 0, w + 1, hgt + 1, r, r), 1);
    }
    InvalidateRect(h, null(), 0);
    if gone {
        ShowWindow(h, SW_HIDE);
        KillTimer(h, T_ANIM);
        KillTimer(h, T_CARET);
        if !RESIDENT.load(std::sync::atomic::Ordering::Relaxed) { DestroyWindow(h); }
    } else if !moving {
        KillTimer(h, T_ANIM);
    }
}

// The bounded local query runs on a worker thread: scanning must not freeze the card
// (Windows killed the launcher once for exactly that). Only the newest query's answer is applied.
const WM_RESULTS: u32 = WM_APP + 8;
static QUERY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ANSWER: std::sync::Mutex<Option<(u64, Vec<String>)>> = std::sync::Mutex::new(None);

unsafe fn refresh(h: HWND) {
    use std::sync::atomic::Ordering::SeqCst;
    let q = st(|s| String::from_utf16_lossy(&s.edit.text));
    let seq = QUERY_SEQ.fetch_add(1, SeqCst) + 1;
    if q.trim().is_empty() {
        return apply_results(h, vec![]);
    }
    let settings = settings_catalog::matches(&q);
    if !settings.is_empty() { apply_results(h, settings.clone()); }
    let hw = h as isize;
    std::thread::spawn(move || {
        // Continue a few bounded slices; cancel immediately on another query/close.
        // Only post a new result set when it changed, avoiding selection resets.
        // Publish Start Menu apps before traversing user files or NTFS metadata.
        let apps = local_index::ranked(&q, settings.into_iter().chain(local_index::quick_apps(&q, seq)));
        if QUERY_SEQ.load(SeqCst) != seq { return; }
        let mut previous: Option<Vec<String>> = None;
        if !apps.is_empty() {
            previous = Some(apps.clone());
            publish_results(hw, seq, apps.clone());
        }
        for _ in 0..6 {
            if QUERY_SEQ.load(SeqCst) != seq { break; }
            let (res, more) = local_index::query(&q, seq);
            let res = local_index::ranked(&q, apps.iter().cloned().chain(res));
            if QUERY_SEQ.load(SeqCst) != seq { break; }
            if previous.as_ref() != Some(&res) {
                previous = Some(res.clone());
                publish_results(hw, seq, res);
            }
            if !more { break; }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
    });
}

// Serialize publication and reject stale answers while holding the result lock.
fn publish_results(hw: isize, seq: u64, results: Vec<String>) {
    let mut answer = ANSWER.lock().unwrap();
    if QUERY_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq { return; }
    *answer = Some((seq, results));
    drop(answer);
    unsafe { PostMessageW(hw as HWND, WM_RESULTS, 0, 0); }
}

unsafe fn apply_results(h: HWND, res: Vec<String>) {
    st(|s| {
        let selected = s.results.get(s.sel).cloned();
        s.results = res;
        s.menu = None;
        let next = selected.as_ref().and_then(|p| s.results.iter().position(|r| r == p)).unwrap_or(0);
        s.sel = next; s.top = s.top.min(next).min(s.results.len().saturating_sub(1));
        if next >= s.top + MAX_ROWS { s.top = next + 1 - MAX_ROWS; }
        s.sel_f = (s.sel - s.top) as f32;
        s.th = target_height(s);
    });
    start_anim(h);
}

unsafe fn open(h: HWND, reveal: bool) {
    open_with_verb(h, reveal, false);
}

unsafe fn open_with_verb(h: HWND, reveal: bool, admin: bool) {
    if st(|s| s.run) {
        return run_selected(h, false); // explicit Run, without automatic elevation
    }
    let Some(p) = st(|s| if s.rename.is_some() { None } else { s.results.get(s.sel).cloned() }) else { return };
    let settings = settings_catalog::title(&p).is_some();
    if settings && (reveal || admin) { return; } // a URI is not a file or elevated executable
    if reveal {
        hide(h);
        local_index::reveal(&p);
    } else {
        // Initialize the shell's COM apartment and report launch failures instead of hiding silently.
        use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
        let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        st(|s| s.busy = true);
        let verb = wide(if admin { "runas" } else { "open" });
        let result = ShellExecuteW(h, verb.as_ptr(), wide(&p).as_ptr(), null(), null(), SW_SHOWNORMAL) as isize;
        st(|s| s.busy = false);
        if hr >= 0 { CoUninitialize(); }
        if result > 32 { hide(h); }
        else { ask_box(h, &format!("Cannot open this result (ShellExecute code {result}):\n{p}"), MB_OK | MB_ICONERROR); }
    }
}

/// Run mode: starts the selected row (the typed text unless another row was picked), from the user's folder
/// like the Windows Run box. Only what started goes into the history.
unsafe fn run_selected(h: HWND, _admin: bool) {
    use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
    let Some(line) = st(|s| s.results.get(s.sel).cloned()) else { return };
    let (file, args) = run::split_cmd(&run::expand(&line), |p| std::path::Path::new(p).exists());
    hide(h);
    let (verb, file_w, args_w, dir_w) = (wide("open"), wide(&file), wide(&args), wide(&std::env::var("USERPROFILE").unwrap_or_default()));
    let mut ei: SHELLEXECUTEINFOW = zeroed();
    ei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    ei.fMask = SEE_MASK_FLAG_NO_UI;
    ei.lpVerb = verb.as_ptr();
    ei.lpFile = file_w.as_ptr();
    ei.lpParameters = if args.is_empty() { null() } else { args_w.as_ptr() };
    ei.lpDirectory = dir_w.as_ptr();
    ei.nShow = SW_SHOWNORMAL;
    if ShellExecuteExW(&mut ei) != 0 {
        run::remember(&line);
    } else if GetLastError() != ERROR_CANCELLED {
        note(&winrust_common::tf!("Не удалось найти «{}». Проверьте имя и попробуйте ещё раз.", "Windows cannot find '{}'. Make sure you typed the name correctly, and then try again.", ja: "Windows が '{}' を見つけられません。名前が正しいか確認して、もう一度お試しください。", pt: "O Windows não encontrou '{}'. Verifique se digitou o nome corretamente e tente novamente.", zh: "Windows 找不到“{}”。请检查名称拼写是否正确，然后重试。", file), MB_ICONERROR);
    }
}

fn move_sel(delta: isize) {
    st(|s| {
        if s.results.is_empty() || s.rename.is_some() {
            return;
        }
        s.sel = (s.sel as isize + delta).clamp(0, s.results.len() as isize - 1) as usize;
        if s.sel >= s.top + MAX_ROWS {
            s.top = s.sel + 1 - MAX_ROWS;
        }
        if s.sel < s.top {
            s.top = s.sel;
        }
    });
}

fn row_at(y: i32) -> Option<usize> {
    st(|s| {
        let rel = y as f32 - (INPUT_H + PAD) as f32 * s.scale;
        let row = (rel / (ROW_H as f32 * s.scale)).floor();
        (rel >= 0.0 && (row as usize) < MAX_ROWS && s.top + (row as usize) < s.results.len()).then(|| s.top + row as usize)
    })
}

unsafe fn on_char(h: HWND, c: u16) {
    if st(|s| s.menu.is_none() && s.edit.input(c)) { edited(h, true); }
}

unsafe fn edited(h: HWND, changed: bool) {
    st(|s| s.caret = true);
    if changed { text_changed(h); } else { InvalidateRect(h, null(), 0); }
}

unsafe fn input_key(h: HWND, key: u16, ctrl: bool, shift: bool) -> bool {
    let changed = match key {
        0x41 if ctrl => { st(|s| s.edit.select_all()); false }
        0x43 | 0x58 if ctrl => {
            let data = st(|s| s.edit.text[s.edit.selection()].to_vec());
            clipboard::copy(h, &data) && key == 0x58 && st(|s| s.edit.remove(false, false))
        }
        0x56 if ctrl => clipboard::paste(h).is_some_and(|v| st(|s| s.edit.insert(&v))),
        0x5a if ctrl => st(|s| s.edit.undo()),
        VK_LEFT | VK_RIGHT => { st(|s| s.edit.step(key == VK_RIGHT, shift, ctrl)); false }
        VK_HOME | VK_END => { st(|s| { let p = if key == VK_HOME {0} else {s.edit.text.len()}; s.edit.move_to(p, shift); }); false }
        VK_BACK | VK_DELETE => st(|s| s.edit.remove(key == VK_DELETE, ctrl)),
        VK_INSERT if ctrl => { let data = st(|s| s.edit.text[s.edit.selection()].to_vec()); clipboard::copy(h, &data); false }
        VK_INSERT if shift => clipboard::paste(h).is_some_and(|v| st(|s| s.edit.insert(&v))),
        _ => return false,
    };
    edited(h, changed); true
}

unsafe fn text_changed(h: HWND) {
    QUERY_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst); // any answer still in flight is for older text
    if st(|s| s.rename.is_some()) {
        // editing a file name: the results must stay put
    } else if st(|s| s.run) {
        // Run mode: history and folder entries are local and quick, no service to ask
        let (res, src): (Vec<_>, Vec<_>) = st(|s| run::suggest(&String::from_utf16_lossy(&s.edit.text), &run::history(), &s.programs)).into_iter().unzip();
        apply_results(h, res);
        st(|s| s.run_src = src);
    } else if st(|s| s.edit.text.is_empty()) {
        KillTimer(h, T_DEBOUNCE);
        st(|s| {
            s.results.clear();
            (s.top, s.sel, s.sel_f) = (0, 0, 0.0);
            s.th = target_height(s);
        });
        start_anim(h);
    } else {
        st(|s| { s.results.clear(); s.top=0; s.sel=0; s.sel_f=0.0; s.th=target_height(s); });
        SetTimer(h, T_DEBOUNCE, 70, None); // wait for a pause in typing before asking
    }
    InvalidateRect(h, null(), 0);
}

/// Fonts and frame of the current WinRust style: at start, and again when the topbar broadcasts a style change.
unsafe fn apply_style(main: HWND) {
    let scale = st(|s| s.scale);
    let font = |px: i32, weight: i32, face: &str| {
        CreateFontW(-((px as f32 * scale).round() as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, wide(face).as_ptr()) as isize
    };
    let face = ui_face();
    let fonts = [font(22, 400, face), font(16, 600, face), font(13, 400, face), font(20, 400, winrust_common::style::icon_face()), font(12, 400, face)];
    for f in st(|s| std::mem::replace(&mut s.fonts, fonts)) {
        if f != 0 {
            DeleteObject(f as _);
        }
    }
    // Windows 11: rounded corners (square in the terminal and tiling styles), dark frame, border colour. Windows 10 rejects the corner attribute.
    let square = style().square();
    let (round, dark, border) = (if square { 1i32 } else { 2i32 }, !style().light() as i32, rgb(c_border()) as i32);
    let hr = DwmSetWindowAttribute(main, 33, &round as *const _ as _, 4);
    DwmSetWindowAttribute(main, 20, &dark as *const _ as _, 4);
    DwmSetWindowAttribute(main, 34, &border as *const _ as _, 4);
    st(|s| s.round_with_region = hr != 0 && !square);
    if square {
        SetWindowRgn(main, null_mut(), 1);
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == winrust_common::style::msg() {
        winrust_common::style::reload();
        apply_style(h);
        InvalidateRect(h, null(), 0);
        return 0;
    }
    match m {
        WM_HOTKEY => {
            // id 1: our Alt+Space; 2: the topbar asks for Run mode (Win+R). The same key again closes, the other switches.
            let run = wp == 2;
            if IsWindowVisible(h) != 0 && st(|s| s.ta > 0.0 && s.run == run) { hide(h) } else { show(h, run) }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) as u32 == WA_INACTIVE && st(|s| s.ta > 0.0 && !s.busy) {
                hide(h);
            }
            0
        }
        WM_TIMER => {
            match wp {
                T_DEBOUNCE => {
                    KillTimer(h, T_DEBOUNCE);
                    refresh(h);
                }
                T_ANIM => step(h),
                T_CARET => {
                    st(|s| s.caret = !s.caret);
                    InvalidateRect(h, null(), 0);
                }
                _ => {}
            }
            0
        }
        WM_CHAR => {
            on_char(h, wp as u16);
            0
        }

        WM_KEYDOWN => {

            if st(|s| s.menu.is_some()) {
                match wp as u16 {
                    VK_ESCAPE => close_menu(h),
                    VK_RETURN => run_menu(h, st(|s| s.menu.as_ref().map_or(0, |m| m.hot))),
                    k @ (VK_UP | VK_DOWN) => {
                        st(|s| {
                            if let Some(m) = s.menu.as_mut() {
                                let count = menu_labels(&m.path).len();
                                m.hot = if k == VK_DOWN { (m.hot + 1) % count } else { (m.hot + count - 1) % count };
                            }
                        });
                        InvalidateRect(h, null(), 0);
                    }
                    _ => {}
                }
                return 0;
            }
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            if input_key(h, wp as u16, ctrl, shift) { return 0; }
            match wp as u16 {
                VK_ESCAPE => {
                    hide(h)
                }
                VK_RETURN => {
                    if ctrl && shift && !st(|s| s.run) {
                        open_with_verb(h, false, true);
                    } else {
                        open(h, ctrl);
                    }
                }
                0x71 => { show(h, !st(|s| s.run)); }, // F2: Search / Run
                0x72 => { let q = st(|s| String::from_utf16_lossy(&s.edit.text)); local_index::windows_search(&q); hide(h); }, // F3: Windows Search
                0x74 if !st(|s| s.run) => refresh(h), // F5: continue bounded indexing
                0x73 => { DestroyWindow(h); return 0; }, // F4: quit, including opt-in hotkey mode
                VK_DOWN => move_sel(1),
                VK_UP => move_sel(-1),
                VK_NEXT => move_sel(MAX_ROWS as isize),
                VK_PRIOR => move_sel(-(MAX_ROWS as isize)),
                VK_TAB if st(|s| s.run) => {
                    // completes the input with the selected row (a folder row ends in \, so its entries show next)
                    if let Some(r) = st(|s| s.results.get(s.sel).cloned()) {
                        st(|s| { s.edit.select_all(); s.edit.insert(&r.encode_utf16().collect::<Vec<_>>()); s.caret = true; });
                        text_changed(h);
                    }
                }
                _ => return 0,
            }
            start_anim(h);
            0
        }
        WM_MOUSEMOVE => {
            // Windows also sends this when the content under a *still* cursor changes (window appears,
            // rows move), and a resting hand jitters: only a real movement (>= 8 px) may take the
            // selection away from the keyboard.
            let pos = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);

            if let Some(hit) = menu_hit(pos.0, pos.1) {
                if let Some(i) = hit {
                    if st(|s| s.menu.as_mut().is_some_and(|m| std::mem::replace(&mut m.hot, i) != i)) {
                        InvalidateRect(h, null(), 0);
                    }
                }
                return 0;
            }
            let moved = st(|s| {
                let far = (pos.0 - s.mouse.0).abs() + (pos.1 - s.mouse.1).abs() >= 8;
                if far {
                    s.mouse = pos;
                }
                far
            });
            if let Some(i) = moved.then(|| row_at(pos.1)).flatten() {
                if st(|s| std::mem::replace(&mut s.sel, i)) != i {
                    start_anim(h);
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            if st(|s| s.menu.is_some()) {
                return 0;
            }
            move_sel(if ((wp >> 16) as i16) > 0 { -1 } else { 1 });
            start_anim(h);
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            if st(|s| s.menu.is_none() && y >= 0 && y < (INPUT_H as f32 * s.scale) as i32) {
                input_click(h, x, GetKeyState(VK_SHIFT as i32) < 0);
                return 0;
            }

            match menu_hit((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32) {
                Some(Some(i)) => return { run_menu(h, i); 0 },
                Some(None) => return { close_menu(h); 0 },
                None => {}
            }
            if let Some(i) = row_at(((lp >> 16) & 0xffff) as i16 as i32) {
                st(|s| s.sel = i);
                open(h, false);
            }
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            match row_at(y) {
                Some(i) if st(|s| s.rename.is_none() && !s.run) => open_menu(h, i, x, y),
                _ => close_menu(h),
            }
            0
        }
        WM_RESULTS => {
            let a = ANSWER.lock().unwrap().take();
            // drop answers to queries the user has typed past, or that arrive after the card closed
            if let Some((seq, res)) = a {
                if seq == QUERY_SEQ.load(std::sync::atomic::Ordering::SeqCst) && st(|s| s.ta > 0.0 && s.rename.is_none()) {
                    apply_results(h, res);
                }
            }
            0
        }
        WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION => {
            place_ime(h);
            DefWindowProcW(h, m, wp, lp)
        }
        WM_ICONS => {
            let done = std::mem::take(&mut *ICONS_DONE.lock().unwrap());
            st(|s| {
                for (p, i) in done {
                    if let Some(old) = s.icons.insert(p, i).filter(|o| *o != 0 && *o != i) {
                        DestroyIcon(old as _);
                    }
                }
            });
            InvalidateRect(h, null(), 0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(h);
            0
        }
        WM_DESTROY => {
            QUERY_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

// ---------------------------------------------------------------- right-click actions

fn menu_labels(path: &str) -> &'static [&'static str] {
    if settings_catalog::title(path).is_some() { &["Open"] }
    else { &["Open", "Show in folder", "Run as administrator"] }
}
const MENU_W: i32 = 270;
const MENU_ITEM_H: i32 = 32;
const MENU_PAD: i32 = 6;
const DANGER: Rgb = (248, 113, 113);

struct MenuSt {
    x: i32,
    y: i32,
    hot: usize,
    path: String,
}

/// Modal box over the card; `busy` keeps the card from closing when it loses focus to the box.
unsafe fn ask_box(h: HWND, text: &str, flags: u32) -> i32 {
    st(|s| s.busy = true);
    let r = MessageBoxW(h, wide(text).as_ptr(), wide("rs launcher").as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND);
    st(|s| s.busy = false);
    r
}

fn menu_rect(s: &St, m: &MenuSt) -> (i32, i32, i32, i32) {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (w, h) = (p(MENU_W), p(MENU_PAD) * 2 + menu_labels(&m.path).len() as i32 * p(MENU_ITEM_H));
    let l = m.x.min(p(W) - w - p(6)).max(p(6));
    let t = m.y.min(s.height.round() as i32 - h - p(6)).max(0);
    (l, t, l + w, t + h)
}

/// None = no menu open; Some(None) = click outside it; Some(Some(i)) = on item i.
fn menu_hit(x: i32, y: i32) -> Option<Option<usize>> {
    st(|s| {
        let m = s.menu.as_ref()?;
        let (l, t, r, b) = menu_rect(s, m);
        let p = |v: i32| (v as f32 * s.scale).round() as i32;
        Some((x >= l && x < r && y >= t && y < b).then(|| (((y - t - p(MENU_PAD)) / p(MENU_ITEM_H)).max(0) as usize).min(menu_labels(&m.path).len() - 1)))
    })
}

unsafe fn open_menu(h: HWND, row: usize, x: i32, y: i32) {
    st(|s| {
        if let Some(path) = s.results.get(row).cloned() {
            s.sel = row;
            s.menu = Some(MenuSt { x, y, hot: 0, path });
            s.th = target_height(s); // room for the menu even under a single result
        }
    });
    start_anim(h);
}

unsafe fn close_menu(h: HWND) {
    st(|s| {
        if s.menu.take().is_some() {
            s.th = target_height(s);
        }
    });
    start_anim(h);
    InvalidateRect(h, null(), 0);
}

unsafe fn run_menu(h: HWND, i: usize) {
    close_menu(h);
    match i {
        0 => open(h, false),
        1 => open(h, true),
        2 => open_with_verb(h, false, true),
        _ => {}
    }
}
fn note(text: &str, flags: u32) { unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("WinRust Search").as_ptr(), flags); } }
// ---------------------------------------------------------------- drawing

struct View {
    scale: f32,
    fonts: [isize; 5],
    text: Vec<u16>,
    pos: usize,
    selection: std::ops::Range<usize>,
    rows: Vec<(String, String, isize, bool)>, // title, subtitle, icon, settings
    total: usize,
    sel_f: f32,
    caret: bool,
    renaming: bool,
    menu: Option<(i32, i32, usize, &'static [&'static str])>, // left, top, hot item, actions
    selected_settings: bool,
    run: bool,
}

/// A Run-box entry ("cmd", "%appdata%", "control") as a real path the shell has an icon for: %VARIABLES% expanded and a
/// bare name looked up on PATH like Win+R does. Anything else comes back as it was.
unsafe fn icon_path(p: &str) -> String {
    use windows_sys::Win32::Storage::FileSystem::SearchPathW;
    let mut e = String::new();
    let mut rest = p;
    while let Some(a) = rest.find('%') {
        e.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%').and_then(|b| std::env::var(&after[..b]).ok().map(|v| (b, v))) {
            Some((b, v)) => {
                e.push_str(&v);
                rest = &after[b + 1..];
            }
            None => {
                e.push('%');
                rest = after;
            }
        }
    }
    e.push_str(rest);
    if e.contains(['\\', '/', ':']) {
        return e;
    }
    let mut b = [0u16; 520];
    let n = SearchPathW(null(), wide(&e).as_ptr(), wide(".exe").as_ptr(), b.len() as u32, b.as_mut_ptr(), null_mut()) as usize;
    if n > 0 && n < b.len() { String::from_utf16_lossy(&b[..n]) } else { e }
}

// Icons load on a worker thread: SHGetFileInfoW can hang for minutes on a cloud-only file or an offline drive,
// and on the window thread that froze the card for good (#134). Rows show without an icon until it arrives.
const WM_ICONS: u32 = WM_APP + 9;
static ICONS_DONE: std::sync::Mutex<Vec<(String, isize)>> = std::sync::Mutex::new(Vec::new());

/// The input row draws its own caret, so the IME is told where it is: the composition text and the candidate list
/// then open under the typed text instead of at the card's corner, hidden by it (#138).
unsafe fn place_ime(h: HWND) {
    use windows_sys::Win32::UI::Input::Ime::{CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow};
    let (scale, font, text, pos) = st(|s| (s.scale, s.fonts[F_INPUT], s.edit.text.clone(), s.edit.pos));
    let p = |v: i32| (v as f32 * scale).round() as i32;
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = GetDC(h);
    let old = SelectObject(dc, font as _);
    let cx = input_width(dc, &text[..pos]);
    let overflow = (cx - (rc.right - p(24) - p(58) - p(4))).max(0);
    SelectObject(dc, old);
    ReleaseDC(h, dc);
    let x = p(58) + cx - overflow + p(2);
    let (top, bottom) = (p(INPUT_H) / 2 - p(14), p(INPUT_H) / 2 + p(14));
    let imc = ImmGetContext(h);
    if imc.is_null() {
        return;
    }
    let mut cf: COMPOSITIONFORM = zeroed();
    cf.dwStyle = CFS_POINT;
    cf.ptCurrentPos = POINT { x, y: top };
    ImmSetCompositionWindow(imc, &cf);
    let mut cand: CANDIDATEFORM = zeroed();
    cand.dwStyle = CFS_CANDIDATEPOS;
    cand.ptCurrentPos = POINT { x, y: bottom };
    ImmSetCandidateWindow(imc, &cand);
    ImmReleaseContext(h, imc);
}

unsafe fn ensure_icons(h: HWND) {
    st(|s| {
        if s.icons.len() > 300 {
            for (_, i) in s.icons.drain() {
                if i != 0 {
                    DestroyIcon(i as _);
                }
            }
        }
    });
    // a pending path is cached as 0 at once, so it is asked for only once even if its worker never returns
    let need: Vec<String> = st(|s| {
        let need: Vec<String> = s.results.iter().skip(s.top).take(MAX_ROWS).filter(|p| (s.run || settings_catalog::title(p).is_none()) && !s.icons.contains_key(*p)).cloned().collect();
        need.iter().for_each(|p| _ = s.icons.insert(p.clone(), 0));
        need
    });
    if need.is_empty() {
        return;
    }
    let hw = h as isize;
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        for p in need {
            let mut fi: SHFILEINFOW = zeroed();
            let path = wide(&icon_path(&p));
            SHGetFileInfoW(path.as_ptr(), 0x80, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES);
            ICONS_DONE.lock().unwrap().push((p, fi.hIcon as isize));
            PostMessageW(hw as HWND, WM_ICONS, 0, 0); // each icon shows as soon as it is ready
        }
        if hr >= 0 { windows_sys::Win32::System::Com::CoUninitialize(); }
    });
}

unsafe fn paint(h: HWND) {
    ensure_icons(h);
    let v = st(|s| View {
        scale: s.scale,
        fonts: s.fonts,
        text: s.edit.text.clone(),
        pos: s.edit.pos,
        selection: s.edit.selection(),
        rows: s.results.iter().enumerate().skip(s.top).take(MAX_ROWS).map(|(i, p)| {
            let (a, b) = if s.run { run_labels(p, s.run_src.get(i).copied()) } else { labels(p) };
            (a, b, s.icons.get(p).copied().unwrap_or(0), !s.run && settings_catalog::title(p).is_some())
        }).collect(),
        total: s.results.len(),
        sel_f: s.sel_f,
        caret: s.caret,
        renaming: s.rename.is_some(),
        menu: s.menu.as_ref().map(|m| {
            let (l, t, ..) = menu_rect(s, m);
            (l, t, m.hot, menu_labels(&m.path))
        }),
        run: s.run,
        selected_settings: !s.run && s.results.get(s.sel).is_some_and(|p| settings_catalog::title(p).is_some()),
    });
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let (w, hgt) = (rc.right, rc.bottom);
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, w, hgt);
    let old = SelectObject(mem, bmp);
    draw(mem, w, hgt, &v);
    BitBlt(dc, 0, 0, w, hgt, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(h, &ps);
}

unsafe fn fill(dc: HDC, l: i32, t: i32, r: i32, b: i32, c: Rgb) {
    let br = CreateSolidBrush(rgb(c));
    FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, br);
    DeleteObject(br);
}

unsafe fn round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
    let r = if style().square() { 0.5 } else { r }; // a hair of a radius: zero-size arcs would drop the whole shape
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    let d = r * 2.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut b: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c), &mut b);
    GdipFillPath(g, b as *mut GpBrush, path);
    GdipDeleteBrush(b as *mut GpBrush);
    GdipDeletePath(path);
}

unsafe fn text(dc: HDC, font: isize, c: Rgb, mut r: RECT, s: &str, flags: u32) {
    let w: Vec<u16> = s.encode_utf16().collect();
    let old = SelectObject(dc, font as _);
    SetTextColor(dc, rgb(c));
    DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut r, flags | DT_NOPREFIX);
    SelectObject(dc, old);
}

unsafe fn input_click(h: HWND, x: i32, extend: bool) {
    let (scale, font, text, pos) = st(|s| (s.scale, s.fonts[F_INPUT], s.edit.text.clone(), s.edit.pos));
    let p = |v: i32| (v as f32 * scale).round() as i32;
    let mut rc: RECT = zeroed(); GetClientRect(h, &mut rc);
    let dc = GetDC(h); if dc.is_null() { return; }
    let old = SelectObject(dc, font as _);
    let cx = input_width(dc, &text[..pos]);
    let overflow = (cx - (rc.right - p(24) - p(58) - p(4))).max(0);
    let target = (x - p(58) + overflow).max(0);
    let (mut lo, mut hi) = (0, text.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if input_width(dc, &text[..mid]) < target { lo = mid + 1; } else { hi = mid; }
    }
    if lo > 0 && (target - input_width(dc, &text[..lo-1])).abs() < (input_width(dc, &text[..lo]) - target).abs() { lo -= 1; }
    SelectObject(dc, old); ReleaseDC(h, dc);
    st(|s| s.edit.move_to(lo, extend)); edited(h, false);
}

unsafe fn input_width(dc: HDC, t: &[u16]) -> i32 {
    if t.is_empty() { return 0; }
    let mut size: SIZE = zeroed();
    GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
    size.cx
}

unsafe fn draw(dc: HDC, w: i32, hgt: i32, v: &View) {
    let s = v.scale;
    let p = |x: i32| (x as f32 * s).round() as i32;
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, 0, 0, w, hgt, c_bg());

    let (rows_top, row_h) = (p(INPUT_H + PAD), ROW_H as f32 * s);
    let nrows = v.rows.len();

    // anti-aliased shapes first, then text on top
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    if nrows > 0 {
        let y = rows_top as f32 + v.sel_f * row_h;
        round_rect(g, p(PAD) as f32, y + 2.0 * s, (w - 2 * p(PAD)) as f32, row_h - 4.0 * s, 10.0 * s, c_sel());
        round_rect(g, p(PAD + 4) as f32, y + row_h / 2.0 - 10.0 * s, 3.0 * s, 20.0 * s, 1.5 * s, c_accent());
    }
    GdipDeleteGraphics(g);

    // input row
    let mid = p(INPUT_H) / 2;
    let (glyph, gc) = if v.run { ("\u{E756}", c_accent()) } else { ("\u{E721}", c_dim()) }; // Run mode: a prompt, not a magnifier
    text(dc, v.fonts[F_ICON], gc, RECT { left: p(22), top: mid - p(14), right: p(52), bottom: mid + p(14) }, glyph, DT_SINGLELINE | DT_VCENTER);
    let area = RECT { left: p(58), top: mid - p(18), right: w - p(24), bottom: mid + p(18) };
    let shown = String::from_utf16_lossy(&v.text);
    if v.text.is_empty() {
        let hint = if v.run { winrust_common::t!("Программа, папка, документ или сайт", "Type a program, folder, document or website", ja: "プログラム、フォルダー、ドキュメント、Web サイトを入力", pt: "Digite um programa, pasta, documento ou site", zh: "键入程序、文件夹、文档或网站") } else { "Search apps, settings and files  ·  F2 Run / F5 more" };
        text(dc, v.fonts[F_INPUT], c_faint(), area, hint, DT_SINGLELINE | DT_VCENTER);
    } else {
        let old = SelectObject(dc, v.fonts[F_INPUT] as _);
        let cx = input_width(dc, &v.text[..v.pos]);
        let sl = input_width(dc, &v.text[..v.selection.start]);
        let sr = input_width(dc, &v.text[..v.selection.end]);
        SelectObject(dc, old);
        let overflow = (cx - (area.right - area.left - p(4))).max(0);
        let x = area.left - overflow;
        let saved = SaveDC(dc);
        IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
        if !v.selection.is_empty() {
            fill(dc, x + sl, mid - p(15), x + sr, mid + p(15), c_sel());
        }
        text(dc, v.fonts[F_INPUT], c_text(), RECT { left: x, ..area }, &shown, DT_SINGLELINE | DT_VCENTER | DT_NOCLIP);
        if v.caret {
            fill(dc, x + cx + p(1), mid - p(13), x + cx + p(3), mid + p(13), c_accent());
        }
        RestoreDC(dc, saved);
    }
    if v.text.is_empty() && v.caret {
        fill(dc, p(58), mid - p(13), p(58) + p(2), mid + p(13), c_accent());
    }

    if !v.text.is_empty() || nrows > 0 {
        fill(dc, p(PAD + 6), p(INPUT_H) - 1, w - p(PAD + 6), p(INPUT_H), c_border()); // separator
    }
    if nrows == 0 {
        if !v.text.is_empty() {
            text(dc, v.fonts[F_NAME], c_dim(), RECT { left: 0, top: rows_top, right: w, bottom: rows_top + row_h as i32 }, winrust_common::t!("Нет результатов", "No matches yet; F5 to continue scanning", ja: "結果なし", pt: "Nada encontrado", zh: "无结果"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
        return;
    }

    for (i, (name, sub, icon, settings)) in v.rows.iter().enumerate() {
        let y0 = rows_top + (i as f32 * row_h) as i32;
        let isz = p(28);
        if *settings {
            text(dc, v.fonts[F_ICON], c_accent(), RECT { left: p(PAD + 16), top: y0, right: p(PAD + 44), bottom: y0 + row_h as i32 }, "\u{E713}", DT_CENTER | DT_SINGLELINE | DT_VCENTER);
        } else if *icon != 0 {
            DrawIconEx(dc, p(PAD + 16), y0 + (row_h as i32 - isz) / 2, *icon as _, isz, isz, 0, null_mut(), DI_NORMAL);
        }
        let (left, right) = (p(PAD + 16 + 28 + 14), w - p(PAD + 14));
        text(dc, v.fonts[F_NAME], c_text(), RECT { left, top: y0 + p(7), right, bottom: y0 + p(29) }, name, DT_SINGLELINE | DT_END_ELLIPSIS);
        text(dc, v.fonts[F_PATH], c_dim(), RECT { left, top: y0 + p(29), right, bottom: y0 + p(47) }, sub, DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    let foot_y = rows_top + (nrows as f32 * row_h) as i32;
    let more = if v.total > nrows { format!("   \u{2022}   {}", results_text(v.total)) } else { String::new() };
    text(
        dc,
        v.fonts[F_HINT],
        c_faint(),
        RECT { left: p(PAD + 16), top: foot_y + p(4), right: w - p(PAD + 14), bottom: foot_y + p(FOOT_H) },
        &if v.run {
            winrust_common::t!("{21B5} выполнить     Ctrl+Shift+{21B5} от администратора     Tab дополнить     Esc закрыть", "\u{21B5} run     Tab complete     Esc close", ja: "{21B5} 実行     Ctrl+Shift+{21B5} 管理者として実行     Tab 補完     Esc 閉じる", pt: "{21B5} executar     Ctrl+Shift+{21B5} como administrador     Tab completar     Esc fechar", zh: "↵ 运行     Ctrl+Shift+↵ 以管理员身份运行     Tab 补全     Esc 关闭").to_string()
        } else if v.selected_settings {
            "↑↓ select     ↵ open Settings     Right-click menu     Esc close".to_string()
        } else if v.renaming {
            winrust_common::t!("Новое имя     ↵ переименовать     Esc отмена", "Type the new name     \u{21B5} rename     Esc cancel", ja: "新しい名前     ↵ 名前の変更     Esc キャンセル", pt: "Novo nome     ↵ renomear     Esc cancelar", zh: "新名称     ↵ 重命名     Esc 取消").to_string()
        } else {
            winrust_common::tf!("\u{2191}\u{2193} выбор     \u{21B5} открыть     Ctrl+\u{21B5} папка     ПКМ меню     Esc закрыть{}", "\u{2191}\u{2193} select     \u{21B5} open     Ctrl+\u{21B5} folder     Right-click menu     Esc close{}", ja: "\u{2191}\u{2193} 選択     \u{21B5} 開く     Ctrl+\u{21B5} フォルダー     右クリック メニュー     Esc 閉じる{}", pt: "\u{2191}\u{2193} selecionar     \u{21B5} abrir     Ctrl+\u{21B5} pasta     Menu do botão direito     Esc fechar{}", zh: "\u{2191}\u{2193} 选择     \u{21B5} 打开     Ctrl+\u{21B5} 文件夹     右键菜单     Esc 关闭{}", more)
        },
        DT_SINGLELINE | DT_VCENTER,
    );

    if let Some((l, t, hot, actions)) = v.menu {
        let (mw, pad, ih) = (p(MENU_W), p(MENU_PAD), p(MENU_ITEM_H));
        let mh = pad * 2 + actions.len() as i32 * ih;
        let mut g: *mut GpGraphics = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        round_rect(g, l as f32, t as f32, mw as f32, mh as f32, 10.0 * s, c_border());
        round_rect(g, (l + 1) as f32, (t + 1) as f32, (mw - 2) as f32, (mh - 2) as f32, 9.0 * s, c_menu_bg());
        round_rect(g, (l + pad) as f32, (t + pad + hot as i32 * ih) as f32, (mw - 2 * pad) as f32, ih as f32, 7.0 * s, c_menu_hot());
        GdipDeleteGraphics(g);
        for (i, label) in actions.iter().enumerate() {
            let y0 = t + pad + i as i32 * ih;
            let c = c_text();
            text(dc, v.fonts[F_PATH], c, RECT { left: l + pad + p(12), top: y0, right: l + mw - pad, bottom: y0 + ih }, label, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }
}

fn main() {
    let run_mode = std::env::args().any(|a| a == "--run");
    let hotkey = std::env::args().any(|a| a == "--hotkey");
    unsafe {
        SetProcessDPIAware();
        let dc = GetDC(null_mut());
        let scale = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);

        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());

        let hi = GetModuleHandleW(null());
        let cls = wide("WinRustRebuildSearch");
        RegisterClassW(&WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hi,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        });
        let main = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, cls.as_ptr(), wide("rs launcher").as_ptr(), WS_POPUP, 0, 0, 10, 10, null_mut(), null_mut(), hi, null());
        if main.is_null() {
            let msg = wide(&format!("cannot create window (error {})", GetLastError()));
            MessageBoxW(null_mut(), msg.as_ptr(), wide("rs launcher").as_ptr(), MB_ICONERROR);
            return;
        }

        st(|s| s.scale = scale);
        apply_style(main);

        if hotkey && RegisterHotKey(main, 1, MOD_ALT | MOD_NOREPEAT, VK_SPACE as u32) == 0 {
            MessageBoxW(main, wide("Alt+Space is already in use. Opening without the hotkey.").as_ptr(), wide("WinRust Search").as_ptr(), MB_ICONINFORMATION);
        } else if hotkey { RESIDENT.store(true, std::sync::atomic::Ordering::Relaxed); }
        show(main, run_mode);
        if !run_mode {
            if let Some(q) = std::env::args().skip_while(|a| a != "--query").nth(1) {
                st(|s| s.edit.reset(&q.encode_utf16().collect::<Vec<_>>()));
                refresh(main);
            }
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if hotkey { UnregisterHotKey(main, 1); }
        windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token);
    }
}


fn results_text(n: usize) -> String { format!("{n} matches (limited index)") }
