# Static audit — CakeTools v1.0.3

Input: user-supplied WinRust-MacOS-Cake-main.zip, v1.0.2 (archive commit 9f257b6601af07349d4bfe6cf6ecb7126faf8242). Scope: retained Run/Search, helper, shared modules, scripts and packaging. Removed Task Manager rather than changing its internals.

| Finding | Change |
|---|---|
| Custom Task Manager and Ctrl+Shift+Esc override | Removed source, workspace entry, dependencies, build and hotkey routing. Legacy restore kept explicitly opt-in. |
| Standalone Win suppressed | Restore normal Start shortcut; only unmodified Win+S / Win+R intercepted. |
| Up to 100,000 cached paths, 500,000 NTFS records, 48 MiB filename budget (excludes map overhead) | Remove persistent local/MFT index and raw-volume enumeration; bounded streaming fixed-drive search with limited results. Trade-off: partial/slower results, F5/F3 fallback. |
| Unbounded concurrent query and icon workers under rapid typing | One lazy worker with overwriteable mailbox, sequence checks, no shell icon extraction. |
| Synchronous Run program and path enumeration | Immediate typed/known suggestions, asynchronous bounded lookup, no remote/removable autocomplete. |
| Unbounded read of Run history, 48 full undo snapshots | Limit history file read/write size and 16 undo snapshots. |
| Repeated layered window fade/resize/selection/caret rendering | Remove animation and caret timers, GDI+ initialization, transient UI exits on close. GDI text/shape drawing, generic glyphs. |
| Region handle leak if SetWindowRgn fails, missing font cleanup | Delete rejected region and fonts on destruction, validate GDI allocations. |
| Blur code unused by old Search/Run, opaque background | Apply DWM acrylic request with 20% tint, opaque text; system transient/solid fallback. Actual appearance is not guaranteed by API success. |
| Duplicate UI processes on repeated shortcut, old helper coexistence | Child guard, singleton mutex, explicit mode message, old-helper check in start script. |
| Broken startup if old restrictions remain | Document upgrade using saved old settings; no new machine policy or service modifications. |
| No Windows CI in archive | Added Windows GNU build/test workflow, exact 2-exe check and PowerShell parser checks. |

## Verification performed in editing environment

Static source review and structural validation; Cargo/Rust and PowerShell are not installed here, no Windows desktop or physical AMD GPU. No Rust compilation, executable test, visual confirmation, FPS, RAM or VRAM benchmark is claimed. CI is provided to run compilation and unit tests, not a replacement for interactive Windows testing.

## Windows verification before release

- Build succeeds and the artifact has exactly two EXEs. Run as ordinary interactive user, not a service.
- After stopping old helper, Win alone and Ctrl+Shift+Esc open stock Windows features. Win+Shift+S and Win+E still work.
- Win+S and Win+R repeatedly open/close (including repeated press during startup), switch modes, accept Unicode/paste, open Settings and explicit Run commands. Search for `graphics settings`, a Start Menu app and a document. Verify F3/F5 and context actions.
- Compare glass visually against a bright window and dark window, with Windows transparency enabled and disabled. Test at 100% and 150% DPI, sleep/wake, multi-monitor and RDP. Use solid fallback if unreadable.
- Close both cards and measure helper Private Memory and Working Set; repeat 100 open/type/close cycles and observe post-close baseline, process/thread/handle count. Measure DWM and GPU memory separately. Do not treat a single working-set sample as a leak measurement.
- Test idle while gaming and opening the card over games if desired. Fullscreen/exclusive rendering and elevated desktops can limit hotkey behavior. No guarantee of zero FPS impact.

Target: no unbounded resource accumulation; <1 MiB total or growth remains an empirical goal, not a verified result.
