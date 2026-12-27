# Nightwave Plaza Desktop 2.0.0

An unofficial native Rust client for [Nightwave Plaza](https://plaza.one) on Windows 10 and 11 (x64). The player uses egui, eframe and wgpu for its Windows 95-style interface. Fonts, icons and animations are embedded in the executable.

## Build and run

Install stable Rust with the `x86_64-pc-windows-msvc` toolchain, Visual Studio Build Tools with **Desktop development with C++**, and the Windows SDK. Run this command from the repository root.

```powershell
cargo build --release
```

Launch `target\release\nightwave-plaza.exe` directly or copy it to a folder of your choice. For development, run `cargo run -p plaza-app`.

## Using the player

- Choose HLS or MP3, switch to low bitrate, and adjust volume or mute. Windows media controls can play, pause and stop the stream.
- Click the cover for track details or the elapsed time for the sleep timer. Open History and Ratings to browse earlier tracks.
- Sign in to manage your profile and favorites. The account window also handles registration and password resets.
- Settings includes English and Russian, ten themes, minimize to tray and optional Windows startup.
- Click the tray icon to restore the player. Right-click for playback controls and Exit. Closing the main window exits the app. Launching a second copy brings the first one forward.

The player stores settings in `%APPDATA%\nightwave-plaza\config.json` and stores the session token in Windows Credential Manager (`one.plaza.desktop`). Any legacy plaintext token found in `config.json` is migrated automatically and removed from the file.

## Optional Windows installer

Build the release first, then compile the installer with NSIS 3. From PowerShell with a standard NSIS installation, run

```powershell
& "${env:ProgramFiles(x86)}\NSIS\makensis.exe" installer\plaza.nsi
```

The installer is written to `target\release\Nightwave-Plaza-2.0.0-x64-setup.exe`. It installs for the current Windows user, adds a Start menu shortcut and registers an uninstaller. Updating or uninstalling stops the installed player, including when it is hidden in the tray. Uninstalling preserves the configuration file.

## Project layout

| Path | Purpose |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Workspace, release profile and locked dependencies |
| `crates/plaza-core/src` | HTTP API, configuration, state snapshots and artwork cache |
| `crates/plaza-core/src/audio` | Stream loading, HLS parsing, Symphonia decoding and CPAL output |
| `crates/plaza-app/src/ui` | Main player, dialogs and Win95 widgets |
| `crates/plaza-app/src/backend` | Background account and settings operations |
| `crates/plaza-app/src/platform` | Windows media controls, tray, startup and single instance |
| `crates/plaza-app/assets`, `crates/plaza-app/build.rs` | Embedded artwork, fonts and Windows executable resources |
| `installer/plaza.nsi` | Per-user NSIS installer |

## Verification

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The optional desktop test needs an interactive Windows session. The live audio example uses the network and plays five seconds on the default output device.

```powershell
cargo test -p plaza-app native_lifecycle -- --ignored
cargo run -p plaza-core --example live -- hls
```

## Credits and license

Based on [Nightwave Plaza](https://github.com/nightwaveplaza/plaza). See [LICENSE](LICENSE) for the MIT license.
