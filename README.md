# CakeTools v1.0.2 — Settings & Hotkey Update

Standalone Windows tools derived from WinRust MacOS Cake v1.2.0. Windows Explorer remains the system shell. No installer, ShellCore, Topbar, Explorer replacement or Settings replacement.

| Shortcut | Tool |
|---|---|
| Win (alone) | Suppress Start menu while helper is active |
| Win + S | Rust Search |
| Win + R | Rust Run |
| Ctrl + Shift + Esc | Rust Task Manager |

## v1.0.2

- Search now includes a small built-in catalog of 72 Windows Settings pages, independent of WSearch. Search `graphic settings`, `graphics settings`, `GPU settings` or `refresh rate` and press Enter to launch the matching `ms-settings:` URI. Availability depends on Windows version, edition and hardware; this is not a complete clone of the localized stock Settings index.
- Standalone left/right Win presses are intended to suppress Start while the hotkey helper is active. Other Windows shortcuts are passed through; Start remains accessible by mouse or Ctrl+Esc. Stop the helper to restore standalone Win. Validate the behavior on Windows before release.
- Search avoids stale worker-result publication and redundant icon lookup; no new service, dependency, polling timer or registry change. Existing Task Manager, TextInputFix and stock backup/restore are retained.

## Search controls

- Enter: open selected result.
- Ctrl + Enter: show in folder.
- Ctrl + Shift + Enter: run as administrator (standard Windows elevation).
- Right-click: Open, Show in folder, Run as administrator.
- Search publishes Settings results immediately after the typing debounce, publishes app results early, ranks applications ahead of files, deduplicates app shortcuts and reports launch errors.
- Search and Run support Ctrl+C/V/X/A/Z, selection with Shift+arrow keys, Home/End, and Ctrl+arrow word navigation. Task Manager is unchanged.

## Build (Windows, PowerShell 5.1)

Requires Rust GNU target `x86_64-pc-windows-gnu`, Git and MSYS2 MINGW64 binutils. Run `./Build-CakeTools.ps1`. Existing output is never overwritten; use `-Output` to choose another folder. The output contains the three EXEs, scripts and hashes. Search and Run share one EXE.

## Use

In output folder: `./Run-CakeTools.ps1 -Mode Start`, test all three shortcuts, then `./Run-CakeTools.ps1 -Mode Enable` for Startup. Do not move the active bin directory.

Optional stock restrictions, from PowerShell Administrator in the output directory: `./Disable-Stock.ps1`. To undo: `./Restore-Stock.ps1`. Keep the saved backup in LocalAppData/CakeTools. Legacy manual changes can be restored using CakeTools-WSearch-Backup.xml.

Stock restrictions are opt-in, not a supported complete Windows 10 Search removal. These machine/user changes are optional and reversible but may interfere with Windows features. Do not use them if a dependable stock recovery path is required. They stop/disable WSearch, set a SearchApp IFEO debugger, set NoRun and redirect taskmgr via IFEO to a copy in Program Files. Search from Start/Explorer/Outlook may be affected; NoRun affects stock Run/New Task; keep a PowerShell window available. Restore scripts remove only matching overrides and restore saved service settings. Previously overwritten NoRun cannot be reconstructed. Test screenshot, Start, MyDockFinder and other shell functions. The current user account is affected by NoRun; IFEO and WSearch are machine-wide. No Windows binaries are deleted, no UAC/Winlogon changes. No promised system RAM saving.

## Source and licensing

Original WinRust: https://github.com/Lemxy/WinRust. Source from WinRust MacOS Cake commit in source-commit.txt plus SearchFix and AdminFix patches applied before publishing, followed by TextInputFix and the v1.0.2 Settings/hotkey changes. No installer or prebuilt executables in the repository. Retain upstream licenses, contributors and notices. Shared code may retain the WinRustRebuild configuration name and upstream fallbacks. Windows Search fallback may be degraded when stock restrictions are enabled.
