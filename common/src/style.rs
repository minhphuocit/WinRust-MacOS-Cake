//! Upstream UI styles, shared by the Rebuild programs without Topbar.
//! Programs re-read it at most once a second and repaint at once on the broadcast `set_style` sends (`msg()`).
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, RegisterWindowMessageW};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Normal,
    Terminal, // monospace, green on black, square corners
    Dock,     // the bar is a floating pill in the middle
    Tiling,   // a thin status strip at the top, windows side by side
    Road,     // "White road": light ivory, faint triangles in the background
    Ruby,     // deep ruby, a smooth glossy gradient
    Win98,    // BETA: classic grey, navy accent, square corners, Tahoma
    Win7,     // BETA: Aero-like glass blue
}

pub const ALL: [Style; 8] = [Style::Normal, Style::Terminal, Style::Dock, Style::Tiling, Style::Road, Style::Ruby, Style::Win98, Style::Win7];

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Normal => "normal",
            Style::Terminal => "terminal",
            Style::Dock => "dock",
            Style::Tiling => "tiling",
            Style::Road => "road",
            Style::Ruby => "ruby",
            Style::Win98 => "win98",
            Style::Win7 => "win7",
        }
    }
    /// Unknown or empty text (no file yet, a hand edit) is the normal style.
    pub fn parse(s: &str) -> Style {
        ALL.into_iter().find(|v| v.name().eq_ignore_ascii_case(s.trim())).unwrap_or(Style::Normal)
    }
    /// Square corners everywhere.
    // only the terminal keeps the monospace, square look; tiling uses the same sans and rounded shapes as the rest
    pub fn square(self) -> bool {
        matches!(self, Style::Terminal | Style::Win98)
    }
    /// Still unfinished: the menu marks it with a red BETA.
    pub fn beta(self) -> bool {
        matches!(self, Style::Win98 | Style::Win7)
    }
    pub fn mono(self) -> bool {
        self == Style::Terminal
    }
    /// Dark text on a light background.
    pub fn light(self) -> bool {
        matches!(self, Style::Road | Style::Win98)
    }
}

static CUR: AtomicU8 = AtomicU8::new(u8::MAX); // index into ALL; MAX = not read yet
static READ_AT: AtomicU64 = AtomicU64::new(0); // when the file was last read, ms since the epoch

fn file() -> Option<PathBuf> {
    crate::config::file("style.txt").ok()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn store(s: Style) {
    CUR.store(ALL.iter().position(|&v| v == s).unwrap_or(0) as u8, Relaxed);
    READ_AT.store(now_ms(), Relaxed);
}

/// Reads the file again now (on the "style changed" broadcast).
pub fn reload() {
    // WINRUST_REBUILD_STYLE overrides the file for this process only (to look at a style without switching every window)
    let name = std::env::var("WINRUST_REBUILD_STYLE").ok().or_else(|| file().and_then(|f| crate::config::read_text(&f).ok()));
    store(Style::parse(&name.unwrap_or_default()));
    COLORS_AT.store(0, Relaxed);
    OPACITY_AT.store(0, Relaxed);
}

/// The current style. The file is read again at most once a second, so a program that missed the broadcast still follows.
pub fn style() -> Style {
    if CUR.load(Relaxed) == u8::MAX || now_ms().saturating_sub(READ_AT.load(Relaxed)) > 1000 {
        reload();
    }
    ALL[CUR.load(Relaxed) as usize % ALL.len()]
}

/// Switches this process, writes the choice and tells the other WinRust windows to repaint in it.
pub fn set_style(s: Style) -> std::io::Result<()> {
    crate::config::write_text(&crate::config::file("style.txt")?, s.name())?;
    store(s);
    notify();
    Ok(())
}

/// The broadcast message a window gets when the style changed: call `reload()` and repaint.
pub fn msg() -> u32 {
    static M: AtomicU32 = AtomicU32::new(0);
    match M.load(Relaxed) {
        0 => {
            let n: Vec<u16> = "WinRustRebuildStyleChanged\0".encode_utf16().collect();
            let m = unsafe { RegisterWindowMessageW(n.as_ptr()) };
            M.store(m, Relaxed);
            m
        }
        m => m,
    }
}

/// Colours of one style, as COLORREF (0x00BBGGRR) like GDI wants them.
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: u32,
    pub line: u32,
    pub hover: u32,
    pub active: u32,
    pub accent: u32,
    pub text: u32,
    pub dim: u32,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

/// In the order of `ALL`. Neutral, low-contrast surfaces and one restrained accent (the look of macOS / modern fintech apps).
pub const PALS: [Pal; 8] = [
    // normal: graphite with the Apple system blue
    Pal { bg: rgb(22, 22, 24), line: rgb(46, 46, 50), hover: rgb(36, 36, 40), active: rgb(44, 44, 49), accent: rgb(10, 132, 255), text: rgb(245, 245, 247), dim: rgb(142, 142, 147) },
    // terminal: green on black
    Pal { bg: rgb(8, 11, 9), line: rgb(30, 48, 35), hover: rgb(16, 28, 20), active: rgb(22, 38, 27), accent: rgb(74, 222, 128), text: rgb(204, 232, 212), dim: rgb(98, 132, 108) },
    // dock: midnight ink with indigo
    Pal { bg: rgb(17, 18, 25), line: rgb(40, 42, 56), hover: rgb(29, 31, 42), active: rgb(37, 40, 54), accent: rgb(124, 134, 255), text: rgb(240, 241, 246), dim: rgb(138, 142, 160) },
    // tiling: dark with amber
    Pal { bg: rgb(16, 17, 20), line: rgb(38, 40, 46), hover: rgb(27, 29, 34), active: rgb(35, 37, 43), accent: rgb(245, 182, 82), text: rgb(224, 226, 231), dim: rgb(120, 125, 138) },
    // white road: warm ivory with gold
    Pal { bg: rgb(247, 245, 240), line: rgb(226, 220, 207), hover: rgb(238, 233, 222), active: rgb(232, 225, 210), accent: rgb(176, 134, 52), text: rgb(28, 26, 22), dim: rgb(124, 117, 104) },
    // ruby: deep garnet surfaces, a bright ruby accent, warm rose-white text
    Pal { bg: rgb(26, 7, 13), line: rgb(72, 22, 36), hover: rgb(46, 13, 24), active: rgb(60, 17, 31), accent: rgb(232, 52, 84), text: rgb(252, 238, 241), dim: rgb(178, 126, 139) },
    // win98: button-face grey, navy title colour
    Pal { bg: rgb(192, 192, 192), line: rgb(128, 128, 128), hover: rgb(212, 208, 200), active: rgb(160, 160, 160), accent: rgb(0, 0, 128), text: rgb(0, 0, 0), dim: rgb(64, 64, 64) },
    // win7: Aero glass blue
    Pal { bg: rgb(31, 58, 96), line: rgb(72, 108, 154), hover: rgb(58, 92, 138), active: rgb(74, 112, 160), accent: rgb(120, 190, 255), text: rgb(255, 255, 255), dim: rgb(176, 198, 226) },
];

/// Status colours shared by every style (Apple's dark-mode system green, yellow, red).
pub const GOOD: u32 = rgb(48, 209, 88);
pub const WARN: u32 = rgb(255, 214, 10);
pub const BAD: u32 = rgb(255, 69, 58);

/// Return the 28-byte palette by value: no unbounded cache or leaked allocations.
pub fn pal() -> Pal {
    let base = &PALS[ALL.iter().position(|&s| s == style()).unwrap_or(0)];
    custom_colors().map_or(*base, |o| custom_pal(base, o))
}

/// The style's palette with the user's colours on top. Lines, hover and pressed colours that were not set follow the
/// background and text colours, so changing just the background still gives a consistent bar.
fn custom_pal(base: &Pal, o: [u32; 7]) -> Pal {
    let get = |i: usize, d: u32| if o[i] == u32::MAX { d } else { o[i] };
    let bg = get(0, base.bg);
    let text = get(5, base.text);
    let derive = o[0] != u32::MAX || o[5] != u32::MAX;
    Pal {
        bg,
        line: get(1, if derive { mix(bg, text, 0.12) } else { base.line }),
        hover: get(2, if derive { mix(bg, text, 0.07) } else { base.hover }),
        active: get(3, if derive { mix(bg, text, 0.12) } else { base.active }),
        accent: get(4, base.accent),
        text,
        dim: get(6, if derive { mix(bg, text, 0.55) } else { base.dim }),
    }
}

/// Names of the colours the user can set, in the order of `Pal`'s fields (bg, line, hover, active, accent, text, dim).
pub const COLOR_NAMES: [&str; 7] = ["bg", "line", "hover", "active", "accent", "text", "dim"];

fn colors_file() -> Option<PathBuf> {
    crate::config::file("colors.txt").ok()
}

static COLORS: std::sync::Mutex<[u32; 7]> = std::sync::Mutex::new([u32::MAX; 7]); // COLORREF, u32::MAX = the style's own
static COLORS_AT: AtomicU64 = AtomicU64::new(0);

fn read_colors() -> [u32; 7] {
    parse_colors(&colors_file().and_then(|f| crate::config::read_text(&f).ok()).unwrap_or_default())
}

/// `bg=RRGGBB` pairs, one per line or separated by `;` (colors.txt and the templates); unknown names and junk are skipped.
fn parse_colors(text: &str) -> [u32; 7] {
    let mut o = [u32::MAX; 7];
    for l in text.split(['\n', ';']) {
        if let Some((k, v)) = l.split_once('=') {
            if let (Some(i), Ok(v)) = (COLOR_NAMES.iter().position(|n| *n == k.trim()), u32::from_str_radix(v.trim(), 16)) {
                if v <= 0xFFFFFF { o[i] = rgb((v >> 16) as u8, (v >> 8) as u8, v as u8); }
            }
        }
    }
    o
}

fn colors_text(c: &[u32; 7], sep: &str) -> String {
    c.iter().enumerate().filter(|(_, v)| **v != u32::MAX).map(|(i, v)| format!("{}={:02X}{:02X}{:02X}{sep}", COLOR_NAMES[i], v & 255, (v >> 8) & 255, (v >> 16) & 255)).collect()
}

/// The user's colours (one per `COLOR_NAMES`, u32::MAX = not set), None when none is set. Re-read once a second.
pub fn custom_colors() -> Option<[u32; 7]> {
    let mut c = COLORS.lock().unwrap();
    if now_ms().saturating_sub(COLORS_AT.load(Relaxed)) > 1000 {
        *c = read_colors();
        COLORS_AT.store(now_ms(), Relaxed);
    }
    c.iter().any(|v| *v != u32::MAX).then_some(*c)
}

/// Sets colour `i` (COLORREF; None = back to the style's own) and tells the other WinRust windows to repaint.
pub fn set_custom_color(i: usize, c: Option<u32>) -> std::io::Result<()> {
    if i >= COLOR_NAMES.len() || c.is_some_and(|v| v > 0xFFFFFF) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid palette channel"));
    }
    let mut cur = read_colors();
    cur[i] = c.unwrap_or(u32::MAX);
    save_colors(cur)
}

/// Back to the style's own colours and opacity.
pub fn reset_custom() -> std::io::Result<()> {
    save_colors([u32::MAX; 7])?;
    set_bar_opacity(100)
}

fn save_colors(c: [u32; 7]) -> std::io::Result<()> {
    if c.iter().any(|&v| v != u32::MAX && v > 0xFFFFFF) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid palette"));
    }
    crate::config::write_text(&crate::config::file("colors.txt")?, &colors_text(&c, "\n"))?;
    *COLORS.lock().unwrap() = c;
    COLORS_AT.store(now_ms(), Relaxed);
    notify();
    Ok(())
}

fn notify() {
    let m = msg();
    if m != 0 { unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0) }; }
}

fn opacity_file() -> Option<PathBuf> {
    crate::config::file("bar-opacity.txt").ok()
}

static OPACITY: AtomicU8 = AtomicU8::new(100);
static OPACITY_AT: AtomicU64 = AtomicU64::new(0);

/// How opaque the topbar is, percent (30..=100). Re-read once a second.
pub fn bar_opacity() -> u8 {
    if now_ms().saturating_sub(OPACITY_AT.load(Relaxed)) > 1000 {
        let v = opacity_file().and_then(|f| crate::config::read_text(&f).ok()).and_then(|s| s.trim().parse::<u8>().ok()).map_or(100, |v| v.clamp(30, 100));
        OPACITY.store(v, Relaxed);
        OPACITY_AT.store(now_ms(), Relaxed);
    }
    OPACITY.load(Relaxed)
}

pub fn set_bar_opacity(v: u8) -> std::io::Result<()> {
    let v = v.clamp(30, 100);
    crate::config::write_text(&crate::config::file("bar-opacity.txt")?, &v.to_string())?;
    OPACITY.store(v, Relaxed);
    OPACITY_AT.store(now_ms(), Relaxed);
    notify();
    Ok(())
}

/// A saved look (a "template"): the style, the user's colours and the bar's opacity. One per line of
/// %LOCALAPPDATA%\WinRustRebuild\themes.txt: `name<TAB>style<TAB>opacity<TAB>bg=RRGGBB;text=RRGGBB;`.
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub name: String,
    pub style: Style,
    pub colors: [u32; 7],
    pub opacity: u8,
}

impl Theme {
    fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}", self.name.replace(['\t', '\r', '\n'], " "), self.style.name(), self.opacity, colors_text(&self.colors, ";"))
    }
    fn parse(l: &str) -> Option<Theme> {
        let mut f = l.trim_end_matches('\r').splitn(4, '\t');
        let name = f.next().filter(|n| !n.trim().is_empty())?.to_string();
        let style = Style::parse(f.next()?);
        let opacity = f.next()?.trim().parse::<u8>().ok()?.clamp(30, 100);
        Some(Theme { name, style, colors: parse_colors(f.next().unwrap_or("")), opacity })
    }
    /// What is on screen now.
    pub fn current(name: &str) -> Theme {
        Theme { name: name.into(), style: style(), colors: read_colors(), opacity: bar_opacity() }
    }
    /// Switches every WinRust window to this look.
    pub fn apply(&self) -> std::io::Result<()> {
        // Each individual file is replaced atomically, not a multi-file transaction.
        set_bar_opacity(self.opacity)?;
        save_colors(self.colors)?;
        set_style(self.style)
    }
}

fn themes_file() -> Option<PathBuf> {
    crate::config::file("themes.txt").ok()
}

/// The saved templates, oldest first.
pub fn themes() -> Vec<Theme> {
    themes_file().and_then(|f| crate::config::read_text(&f).ok()).unwrap_or_default().lines().filter_map(Theme::parse).collect()
}

pub fn save_themes(t: &[Theme]) -> std::io::Result<()> {
    crate::config::write_text(&crate::config::file("themes.txt")?, &t.iter().map(|t| t.line() + "\n").collect::<String>())
}

/// Restore default theme without deleting saved templates.
pub fn reset_all() -> std::io::Result<()> {
    Theme { name: String::new(), style: Style::Normal, colors: [u32::MAX; 7], opacity: 100 }.apply()
}

/// A raised surface (a card, a tile): pure white on the light style, a step up from the background on the dark ones.
pub fn card() -> u32 {
    if style().light() { rgb(255, 255, 255) } else { mix(pal().bg, pal().text, 0.06) }
}

/// Text and glyphs drawn on an accent fill.
pub fn on_accent() -> u32 {
    if style().light() || style() == Style::Ruby { rgb(255, 255, 255) } else { pal().bg }
}

/// `a` moved toward `b` by `t` (0..1), per channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * t.clamp(0.0, 1.0)).round() as u32
    };
    ch(0) | ch(8) << 8 | ch(16) << 16
}

/// The White road background over `r`: faceted ivory triangles, a few of them traced in gold.
/// Does nothing in the other styles. Needs GDI+ started (GdiplusStartup) by the program.
pub unsafe fn backdrop(dc: windows_sys::Win32::Graphics::Gdi::HDC, r: windows_sys::Win32::Foundation::RECT, scale: f32) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let ruby = style() == Style::Ruby;
    if !style().light() && !ruby {
        return;
    }
    let mut g: *mut GpGraphics = std::ptr::null_mut();
    if unsafe { GdipCreateFromHDC(dc, &mut g) } != 0 || g.is_null() {
        return;
    }
    let argb = |c: u32, a: f32| ((a.clamp(0.0, 1.0) * 255.0) as u32) << 24 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
    if ruby {
        // smooth: a vertical ruby gradient (lighter on top, near-black garnet below) and a soft gloss over the upper third
        let (x, y, w, h) = (r.left, r.top, (r.right - r.left).max(1), (r.bottom - r.top).max(1));
        unsafe {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let mut br: *mut GpLineGradient = std::ptr::null_mut();
            let p = pal();
            if GdipCreateLineBrushI(&Point { X: x, Y: y }, &Point { X: x, Y: y + h }, argb(mix(p.bg, rgb(150, 18, 42), 0.62), 1.0), argb(mix(p.bg, rgb(0, 0, 0), 0.25), 1.0), WrapModeTileFlipXY, &mut br) == 0 && !br.is_null() {
                GdipFillRectangleI(g, br as *mut GpBrush, x, y, w, h);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            br = std::ptr::null_mut();
            let gh = (h / 3).max(1);
            if GdipCreateLineBrushI(&Point { X: x, Y: y }, &Point { X: x, Y: y + gh }, argb(rgb(255, 255, 255), 0.09), argb(rgb(255, 255, 255), 0.0), WrapModeTileFlipXY, &mut br) == 0 && !br.is_null() {
                GdipFillRectangleI(g, br as *mut GpBrush, x, y, w, gh);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            GdipDeleteGraphics(g);
        }
        return;
    }
    let (x0, y0, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let s = 58.0 * scale.max(0.5);
    let (cols, rows) = ((w / s) as i32 + 2, (h / (s * 0.866)) as i32 + 2);
    // a lattice of equilateral-ish triangles; each vertex nudged by a hash so the facets look cut by hand
    let pt = |i: i32, j: i32| {
        let (hx, hy) = (hash(i, j, 1) - 0.5, hash(i, j, 2) - 0.5);
        let off = if j & 1 == 1 { s * 0.5 } else { 0.0 };
        PointF { X: x0 + i as f32 * s - off + hx * s * 0.34, Y: y0 + j as f32 * s * 0.866 + hy * s * 0.3 - s * 0.4 }
    };
    let palette = pal();
    let gold = palette.accent;
    unsafe {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let mut br: *mut GpSolidFill = std::ptr::null_mut();
        if GdipCreateSolidFill(0, &mut br) != 0 || br.is_null() {
            GdipDeleteGraphics(g);
            return;
        }
        let mut pen: *mut GpPen = std::ptr::null_mut();
        if GdipCreatePen1(0, 1.0, UnitPixel, &mut pen) != 0 || pen.is_null() {
            GdipDeleteBrush(br as *mut GpBrush);
            GdipDeleteGraphics(g);
            return;
        }
        for j in 0..rows {
            for i in 0..cols {
                let (a, b, c, d) = if j & 1 == 0 { (pt(i, j), pt(i + 1, j), pt(i, j + 1), pt(i + 1, j + 1)) } else { (pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i + 2, j + 1)) };
                for (k, tri) in [[a, b, c], [b, d, c]].iter().enumerate() {
                    let v = hash(i, j, 3 + k as u32);
                    // light from the top left: most facets near white, some a touch warmer or greyer
                    let shade = if v < 0.5 { mix(palette.bg, rgb(255, 255, 255), 0.25 + v) } else { mix(palette.bg, rgb(226, 214, 190), (v - 0.5) * 0.45) };
                    GdipSetSolidFillColor(br, argb(shade, 1.0));
                    GdipFillPolygon(g, br as *mut GpBrush, tri.as_ptr(), 3, FillModeAlternate);
                    // facet edges: a hairline of white; one triangle in nine traced in gold
                    let (edge, wd) = if hash(i, j, 7 + k as u32) > 0.84 { (argb(gold, 0.6), 1.0 * scale) } else { (argb(rgb(255, 255, 255), 0.7), 0.6) };
                    GdipSetPenColor(pen, edge);
                    GdipSetPenWidth(pen, wd);
                    GdipDrawPolygon(g, pen, tri.as_ptr(), 3);
                }
            }
        }
        GdipDeletePen(pen);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeleteGraphics(g);
    }
}

/// 0..1 from a lattice point (stable between paints).
fn hash(i: i32, j: i32, salt: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

fn font_file(name: &str) -> bool {
    std::env::var_os("WINDIR").is_some_and(|w| PathBuf::from(w).join("Fonts").join(name).is_file())
}

/// The proportional UI font: Windows 11's Segoe UI Variable where it is installed, else Segoe UI.
pub fn sans_face() -> &'static str {
    static F: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    F.get_or_init(|| if font_file("SegUIVar.ttf") { "Segoe UI Variable Text" } else { "Segoe UI" })
}

/// The UI font of the current style.
pub fn ui_face() -> &'static str {
    match style() {
        s if s.mono() => "Consolas",
        Style::Win98 => "Tahoma",
        _ => sans_face(),
    }
}

/// The icon font: Segoe Fluent Icons (Windows 11, same code points) or Segoe MDL2 Assets.
pub fn icon_face() -> &'static str {
    static F: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    F.get_or_init(|| if font_file("SegoeIcons.ttf") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_junk_is_normal() {
        for s in ALL {
            assert_eq!(Style::parse(s.name()), s);
        }
        assert_eq!(Style::parse(" Tiling\r\n"), Style::Tiling);
        assert_eq!(Style::parse(""), Style::Normal);
        assert_eq!(Style::parse("neon"), Style::Normal);
        assert_eq!(PALS.len(), ALL.len());
    }

    #[test]
    fn palette_overrides_derive_surfaces() {
        let mut o = [u32::MAX; 7];
        o[0] = rgb(0, 0, 0);
        o[5] = rgb(200, 100, 50);
        let p = custom_pal(&PALS[0], o);
        assert_eq!(p.bg, o[0]);
        assert_eq!(p.text, o[5]);
        assert_eq!(p.line, rgb(24, 12, 6));
        assert_eq!(p.accent, PALS[0].accent);
    }

    #[test]
    fn hash_is_stable_and_in_range() {
        assert_eq!(hash(3, 4, 1), hash(3, 4, 1));
        assert!((0..50).all(|i| (0.0..=1.0).contains(&hash(i, -i, 2))));
        assert_eq!(mix(rgb(0, 0, 0), rgb(200, 100, 50), 0.5), rgb(100, 50, 25));
    }

    #[test]
    fn theme_line_round_trips() {
        let mut c = [u32::MAX; 7];
        c[0] = rgb(1, 2, 3);
        c[4] = rgb(250, 128, 0);
        let t = Theme { name: "Ночь\tтест".into(), style: Style::Ruby, colors: c, opacity: 70 };
        let back = Theme::parse(&t.line()).unwrap();
        assert_eq!(back.name, "Ночь тест");
        assert_eq!((back.style, back.colors, back.opacity), (Style::Ruby, c, 70));
        assert_eq!(Theme::parse("a\tnormal\t5\t").unwrap().opacity, 30);
        assert!(Theme::parse("").is_none() && Theme::parse("x\tnormal").is_none());
        let mut one = [u32::MAX; 7];
        one[0] = rgb(1, 2, 3);
        assert_eq!(parse_colors("bg=010203\nzz=1;text=GG"), one);
    }

}

