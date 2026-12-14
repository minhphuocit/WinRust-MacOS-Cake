# CakeTools v1.0.4 — Search & Run Lite

Native, portable Win32 tools for Windows 11 x64. Explorer remains the Windows shell. Two executables: `cake-hotkeys.exe` and `rust-search.exe` (shared Search/Run UI). No custom Task Manager, service, scheduled task, driver or permanent graphics window.

| Shortcut | Action |
|---|---|
| Win+S | Search apps, Windows Settings and files |
| Win+R | Run command, path, URL or document |
| Win alone | Suppressed while helper is running (best effort) |
| Ctrl+Shift+Esc, Win+Shift+S and other shortcuts | Stock Windows behavior |

## v1.0.4 changes

- Restored standalone Win suppression from v1.0.2 without restoring its Task Manager hook or registry policy changes. Physical key-up is passed through if synthetic release injection fails.
- Removed the remaining unused GDI+ backdrop implementation, which referenced a disabled windows-sys feature. Solid fallback draws directly without a full-size temporary bitmap.
- Updated checkout action and build-stage diagnostics. The existing GNU toolchain is retained for compatibility.
- Manual launch: double-click `cake-hotkeys.exe` with `rust-search.exe` alongside it. No Startup registration is needed.

## v1.0.3 changes

- Removed the Task Manager plugin, hotkey, build dependencies and stock-disable script. No new IFEO, NoRun, WSearch or service changes.
- Both cards request a DWM acrylic backdrop with a low (~20%) accent tint. Actual blur and transparency are Windows-controlled; the request may be ignored or look stronger on certain builds. If the accent API rejects the request, try the documented transient backdrop, then use a solid fallback. Use `--solid` for a direct launch, or set the environment variable `CAKETOOLS_SOLID=1` before starting the helper to disable glass. Foreground text stays opaque.
- Removed layered-window fade/slide animation and GDI+ drawing. One temporary GDI buffer per paint, released immediately. No wallpaper capture, custom GPU device, persistent surface or animation timer. Static caret; one debounce timer only while typing. Generic glyphs replace shell-loaded file icons.
- Search uses a single lazy worker, newest-query mailbox and bounded streaming traversal (80 file matches, 24 directory levels, 60,000 visits per scan; F5 continues until exhausted). No USN/MFT index, no 100,000-path cache. Prioritizes Start Menu shortcuts, Settings and user folders; all fixed drives are considered but coverage is intentionally incomplete. F3 opens stock Windows Search for broader coverage. No automatic elevation, no service dependency for the built-in catalog.
- Run shows typed commands and known/history suggestions immediately; bounded disk/registry enumeration and local folder suggestions are asynchronous. History and undo are bounded. Explicit ShellExecute is still supported. Remote/removable folder autocomplete is not scanned; explicit commands can still open those locations.
- Singleton helper and singleton card; Esc, losing focus and launching a result close the UI process. Repeated same shortcut toggles the visible card; the other switches mode. A rapid key press while the window is still starting may be ignored. Only the helper remains while idle; no CPU/GPU polling timer. Hotkey interception remains best effort with elevated/secure desktops and Windows policies.

## Upgrade from v1.0.2

1. In the **old** binary directory, run `powershell -NoProfile -ExecutionPolicy Bypass -File .\Run-CakeTools.ps1 -Mode Disable`. Close any old custom Task Manager windows.
2. **Only if you previously ran Disable-Stock.ps1**, use the old `Restore-Stock.ps1` in an Administrator PowerShell (the saved stock configuration is needed). This restores previous settings including the matching Task Manager redirect; sign out/in if necessary. v1.0.3 retains the legacy restoration scripts, but does not apply any new restrictions. Do not delete unknown IFEO or policy values. If the old backup is missing, inspect the old overrides manually before changing anything.
3. Extract the new artifact into a separate permanent folder. Run `powershell -NoProfile -ExecutionPolicy Bypass -File .\Run-CakeTools.ps1 -Mode Start` as the ordinary interactive user. To enable at login use `-Mode Enable`, to stop use `-Mode Stop`, to remove its Startup shortcut use `-Mode Disable`. Don't move the active folder.

## Controls

Enter opens selected result, Ctrl+Enter reveals a Search file, Ctrl+Shift+Enter explicitly elevates a Search file, right-click opens its context menu. Run starts selected command without automatic elevation; Tab completes it. Esc closes, F2 switches Run/Search, F3 opens native Search, F5 continues a bounded Search scan. Clipboard Ctrl+C/V/X/A/Z, selection and Unicode/IME behavior are retained. Settings results use the built-in URI catalog, including graphics settings and refresh rate.

## Build

GitHub Actions: select **Build CakeTools Windows x64**, Run workflow on the desired branch, and download `CakeTools-Windows-x64-v1.0.4` from Artifacts after success. The workflow compiles and runs unit tests on Windows; it does not test the real desktop or publish a release automatically. Local build requires Rust stable, the `x86_64-pc-windows-gnu` target and MSYS2 MINGW64 GCC/binutils. Run `./Build-CakeTools.ps1 -Output <new-directory>`.

## Memory and limitations

`./Run-CakeTools.ps1 -Mode Status` shows Working Set and Private Memory. When both cards are closed, there should be no `rust-search.exe` process (except a short shutdown transition or modal launch dialog). The helper has a bounded posted-request flag, one latest pending action, and at most one transient launcher thread. No launcher thread is kept while idle. One child handle is retained for singleton launch coordination. While the card is open, DWM, DLLs, GDI surfaces, filesystem/registry lookups and undo history use memory. **No guarantee of <1 MiB total RAM or VRAM, or <1 MiB leak growth, without measured Windows results.** At 100% DPI, a 680×470 32-bit paint buffer alone is about 1.22 MiB before DWM. The buffer is temporary, not a leak. The UI uses no explicit dedicated GPU allocation. DWM can use shared/dedicated graphics memory.

See AUDIT-v1.0.4.md for the latest static-review findings and manual verification; AUDIT-v1.0.3.md is historical. This source was not compiled or visually tested in the editing environment. Retain v1.0.2 for rollback until the new build is verified.

## Licensing

Original WinRust: https://github.com/Lemxy/WinRust. Preserve `source-commit.txt`, licenses, contributors and notices. See NOTICE.md for historical provenance and third-party rights. No licensing or Windows compatibility certification is implied.
