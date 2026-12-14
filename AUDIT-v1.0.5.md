# v1.0.5 static review

Based on the exact v1.0.4 source ZIP. Only the helper's startup path, dependency feature flags, restoration/packaging/documentation and version metadata are changed. Search and Run drawing, data traversal, hotkey state machine, UI process lifetime and DWM settings are unchanged.

- The ordinary helper checks the service status and registry Start value once, before installing its keyboard hook. All SCM and process handles are closed. No polling or persistent worker added.
- WSearch absent or already disabled/stopped: no UAC and no change. Otherwise Windows PowerShell from System32 is elevated via ShellExecuteExW / runas with a fixed embedded command; no external script is elevated. UAC cancellation, access failure, timeout or nonzero exit are reported; hotkeys continue. Service change is checked again after exit.
- The elevated command stores original service startup/delayed-start/running state in a machine-wide registry DWORD before any service change. Repeated launches do not replace it. Active dependent services are not forcibly stopped. The service stop waits at most 15 seconds for the target state. The helper waits at most 45 seconds after process creation; an operation that exceeds that bound may still finish later. Complete the launch/UAC operation before restoring.
- Restore-Stock.ps1 is self-contained, administrator-only, and the only PowerShell script packaged for portable use. It restores the original service configuration and runtime state, stops processes from its own directory, verifies results and retains state on failure. Legacy v1.0.2 restrictions require the original restore script. The new release does not create or remove any Startup shortcut.
- Added base64 encoding tests and command length test. CI parses the actual embedded PowerShell and verifies exactly one packaged script. It does not invoke the service-changing operation.

## Verification still required on Windows

1. Clean machine with WSearch running: approve UAC; check Disabled/Stopped, Win+R/S, standalone Win suppression, Task Manager unchanged. Check Search/Run launched programs are not elevated.
2. Repeat launch with WSearch disabled: no new UAC; restore should still recover original state. Cancel UAC: warning, working hotkeys, no change.
3. Run restore from an administrator PowerShell in the extracted folder: verify original delayed auto/manual/disabled and running status; confirm helper stops and stock hotkeys return. Re-run restore: no change. Test previously disabled/stopped service: no recorded state and restore does not enable it.
4. Compare idle private memory and working set with v1.0.4, repeat opening/closing UI; verify no resident PowerShell process, no Startup registration, and no unintended service changes.

No local Rust toolchain, PowerShell interpreter or Windows runtime was available. Windows compilation, unit tests, service transitions and actual RAM/VRAM measurements remain unverified. The previous v1.0.4 workflow result was not provided.
