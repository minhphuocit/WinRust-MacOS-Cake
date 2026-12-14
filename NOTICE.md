# Source and distribution notices

- Original project: https://github.com/Lemxy/WinRust, source archive commit recorded as `fb1688a69ff897fdfdb29373b6082c99a5207510`. Retain `LICENSE-MIT`, `LICENSE-APACHE` and `CONTRIBUTORS.md`.
- MacTraffic Native v1.0.2: integrated renderer adapted from the user-supplied source archive. `LICENSE-MACTRAFFIC` contains GPL v3. Add the exact public MacTraffic repository URL and its original copyright notices if available before publication. This kit does not transfer or relicense third-party rights.
- ReShell Lite 1.0.0 has separate source and MIT/Apache license files. Setup is an independent PowerShell wrapper around the user integration and ReShell management scripts.
- Keep the original source headers, pinned Cargo lockfiles, build scripts and release source archive. Before public distribution, verify upstream resource/artwork rights, dependency license notices and corresponding-source obligations; use the GPL-compatible terms applicable to combined renderer-containing works. The packaging kit does not certify license compliance or provide code signing/security certification.
- Changes: stage 01–05 adaptations, v1.0.1–v1.0.3 fixes, ReShell Lite and public setup. Historical provenance documents may describe earlier limitations; current behavior and limits are described in README.
- v1.1.0 adds a new read-only NTFS metadata enumerator based on documented Microsoft FSCTL_ENUM_USN_DATA, a bounded local fallback, and a native Rust self-extracting Setup launcher using PowerShell/WinForms. It does not incorporate the upstream raw-sector scanner or automatically elevate Search.

- v1.2.0 replaces the wallpaper backdrop with a DWM accent request and alpha-aware custom-pane buffers, adds selectable per-user install location and an integrated Task Manager hotkey in ReShell and a default WinRustOS install directory. Stock Windows shell and taskmgr remain installed.

- CakeTools v1.0.1–v1.0.2: standalone Search/Run, Task Manager and hotkey helper only. ReShell, Setup and Topbar references above are historical, not included in the current distribution. Settings catalog uses documented Microsoft URI identifiers; original notices remain intact.

- CakeTools v1.0.3 removes the custom Task Manager, unused caption/settings modules and NTFS metadata index. It retains upstream notices and uses a bounded native Search/Run implementation with DWM backdrop. No third-party rights are transferred.
