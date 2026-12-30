# NetLock PC

Ultra-lightweight, 100% offline Windows 10/11 per-app firewall built with pure Rust and `windows-rs` (Win32 + Direct2D/DirectWrite).

## Features
- **Strictly offline**: Zero networking, zero telemetry, zero update checks.
- **Tiny single-file executable**: ~401 KB release `.exe` (`NetLockPC.exe`) and ~675 KB standalone installer (`NetLockPC-Setup.exe`).
- **Per-app Windows Firewall rules**: Creates deterministic `NetLock_OUT_<hex>` and `NetLock_IN_<hex>` block rules scoped strictly to group `"NetLock Firewall"`.
- **Smart discovery**: Automatically finds installed apps (`Program Files`, `%LOCALAPPDATA%`, `%LOCALAPPDATA%\Programs`, `%USERPROFILE%\.gemini\bin`), Start Menu shortcuts, Registry Uninstall entries, and running processes — plus manual **+ Add .exe**.
- **Clean UI**: AMOLED Dark & Light modes, live search, **System Only** / **Installed** filter, **Blocked** count, and **History** tab for unblocked apps.
- **Background & Startup**: Automatically starts silently in the system tray when Active and exits cleanly when switched to Inactive. Hovering the tray icon shows active status and blocked app count.
- **Emergency Recovery**: Run `NetLockPC.exe --panic-reset` from an elevated terminal to remove all NetLock firewall rules.

## Build
```powershell
cargo test
cargo build --release
```

To build the shareable installer:
```powershell
cargo build --release --manifest-path installer\Cargo.toml
```

## Safety Rules
- Never blocks its own executable.
- Never enables the firewall with an empty blocked list.
- Never modifies Windows Firewall rules outside group `"NetLock Firewall"`.
