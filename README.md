# CakeTools v1.0.5 — Search & Run Lite

Portable native Win32 tools for Windows 11 x64. Two executables: `cake-hotkeys.exe` (manual launcher) and `rust-search.exe` (on-demand Search/Run UI). Explorer and the original Windows Task Manager remain intact. No custom Task Manager, background service, scheduled task, driver or Startup registration.

| Shortcut | Action |
|---|---|
| Win+S | CakeTools Search |
| Win+R | CakeTools Run |
| Win alone | Suppressed while helper is running (best effort) |
| Ctrl+Shift+Esc, Win+Shift+S and other shortcuts | Stock Windows behavior |

## Run manually

Extract the entire portable ZIP to one folder. Double-click **cake-hotkeys.exe** as the normal interactive user, not as administrator. Keep `rust-search.exe` in the same folder. There is no separate Disable-Stock script and no automatic Startup registration.

On launch, the helper checks Windows Search (`WSearch`). If installed and not already disabled/stopped, it requests UAC approval for a short-lived Windows PowerShell command embedded in the EXE. It sets only WSearch to Disabled, stops it without forcing dependent services, and verifies both states. The helper and its UI children do not inherit elevated privileges from that command. If UAC is declined or the operation fails, a warning appears and hotkeys remain available. No ongoing service polling or PowerShell process is required. WSearch remains disabled after the helper closes and after reboot; it is not automatically restored on exit.

Windows Search indexing, Explorer indexed searches and Outlook search may be affected. Windows Search UI itself is not killed or redirected. F3 can still open stock Search but index-based results may be reduced. No IFEO, NoRun, Explorer, StartMenuExperienceHost, Task Manager, driver, power-plan or other service modifications are made. To preserve restoration accuracy, one machine-wide registry DWORD stores the original WSearch startup/delayed-start/running state only before the first change. No separate backup file is created. Already disabled/stopped WSearch is left untouched.

## Restore stock

Wait until the launch/UAC operation has completed. Open Administrator PowerShell in the **same extracted folder** and run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Restore-Stock.ps1
```

The script stops this folder's CakeTools processes, restores the original WSearch startup and running states, verifies the result, and removes the saved state only on success. It does not reset unrelated Windows settings. If no v1.0.5 state exists it leaves WSearch unchanged. Launching `cake-hotkeys.exe` again will apply the optimization again.

For an upgrade: close old CakeTools processes, remove any old CakeTools Startup shortcut if you enabled it, and if you used **v1.0.2 Disable-Stock.ps1**, run that version's original Restore-Stock script with its saved configuration first. v1.0.5 does not modify or guess legacy IFEO/NoRun values. Keep the original scripts until the old restrictions are restored.

## Search, Run and memory

- Both cards request DWM acrylic with about 20% tint. The compositor controls real blur/transparency. If unavailable the UI falls back to a solid background. Set `CAKETOOLS_SOLID=1` to disable glass.
- Esc, losing focus and launching a result close the UI process. F2 switches modes; F3 opens stock Search; F5 continues a bounded scan. Enter opens the result, Ctrl+Enter reveals a Search file, Ctrl+Shift+Enter explicitly elevates a Search file, and right-click opens its context menu. Run supports Tab completion, command history and explicit commands.
- Search retains no full-disk index or 100,000-path cache. One lazy worker, bounded scan (80 matches, 24 directory levels, 60,000 visits per scan), generic glyphs, no icon worker, GDI+ or animation timer. Only the hotkey helper remains when both cards are closed, with no idle launcher thread or polling. The service optimization allocates no dedicated GPU resources and adds no recurring task.
- The helper keeps its existing bounded diagnostic log (`cake-hotkeys.log`); no keystrokes are logged. No artificial working-set trimming. Sub-1-MiB total RAM, VRAM or leak growth is not guaranteed and must be measured on Windows. A temporary paint buffer and DWM memory can exceed 1 MiB when a card is visible.

## Build

GitHub Actions: **Build CakeTools Windows x64**, download `CakeTools-Windows-x64-v1.0.5` after the workflow succeeds. It runs Cargo unit tests, checks PowerShell syntax (including the embedded command), and packages the two EXEs with only `Restore-Stock.ps1` as a portable script. Tests do not disable WSearch on the build runner. Local build requires Rust stable, x86_64-pc-windows-gnu and MSYS2 MINGW64 GCC/binutils: `./Build-CakeTools.ps1 -Output <new-directory>`. No Rust installation is required for portable use.

See AUDIT-v1.0.5.md. The changes were statically inspected but not compiled or run on Windows in the editing environment. Keep the previous build until verified.

## Licensing

Original WinRust: https://github.com/Lemxy/WinRust. Preserve source-commit.txt, licenses, contributors and notices. See NOTICE.md for historical provenance and third-party rights.
