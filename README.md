# Nightwave Plaza Desktop (Windows)

An unofficial, lightweight Windows x64 desktop client for **[Nightwave Plaza](https://plaza.one)**, built with **Rust + Tauri v2 + Vue 3** on top of the official [nightwaveplaza/plaza](https://github.com/nightwaveplaza/plaza) frontend.

Instead of bundling a full Chromium runtime (~240+ MB with Electron), this Tauri v2 build uses the system WebView2 runtime and produces a **~5 MB** standalone portable executable and a **~2.6 MB** NSIS installer while launching instantly from a local bundled frontend (`dist`).

## Features

- **Frameless Windows 95 UI (`454Г—205`)**
  - Runs without standard OS window borders (`decorations: false`) in a compact retro player layout auto-fitted to the player content via `ResizeObserver`.
  - Drag the window by its Windows 95 title bar (`data-tauri-drag-region`) and use the title bar buttons to minimize natively or hide to the system tray.
  - Automatically expands and centers into a classic Nightwave Plaza desktop view when opening secondary windows (`About`, `Play History`, `Ratings`, `Support Us`, `Settings`, `Profile`, `Song Info`, `Sleep Timer`, `News`), then shrinks back to compact mode when closed.
- **System Tray (`TrayIconBuilder`)**
  - Closing the main window hides it to the Windows system tray rather than terminating playback.
  - Left-clicking the tray icon toggles window visibility.
  - Right-click context menu shows the current track (dynamically updated disabled status item), `Play` / `Pause` toggle, **РћС‚РєСЂС‹С‚СЊ РѕРєРЅРѕ** (Open window), and **Р’С‹С…РѕРґ** (Exit).
- **Windows SMTC & Hardware Media Keys (`souvlaki`)**
  - Integrates with Windows 10/11 System Media Transport Controls (`souvlaki::MediaControls`) bound to the main window `HWND`.
  - Publishes track title, artist, album, cover artwork, and playback state/timeline to the Windows media overlay, and handles hardware `Play` / `Pause` / `Stop` / `Toggle` media keys even while minimized to the tray (with WebView2's duplicate Chromium media key handling disabled via `--disable-features=HardwareMediaKeyHandling,MediaSessionService`).
- **Single Instance Protection (`tauri-plugin-single-instance`)**
  - Prevents launching a second copy of the application; running the `.exe` again restores, unminimizes, and focuses the existing window.
- **Native Rust API Proxy (`reqwest`)**
  - Routes `https://api.plaza.one` requests through a dedicated `api_request` Tauri command (`reqwest` with Windows `native-tls`) and `Bearer` token authentication (`v2/auth/token`), keeping WebView2 security enabled without CORS issues.
- **Audio Streaming, Live Metadata & 13 Languages**
  - Streams HLS audio (`https://radio.plaza.one/hls`) via `hls.js` with MP3 (`https://radio.plaza.one/mp3` / `mp3_low`) fallback and Web Audio visualizer.
  - Syncs now-playing metadata immediately from `v2/status`, listens for live updates over Socket.IO (`https://plaza.one/ws`) or Laravel Reverb when configured, and polls as a fallback.
  - Includes 13 built-in interface localizations (`en-US`, `ru-RU`, `uk-UA`, `de-DE`, `es-ES`, `fr-FR`, `it-IT`, `ja-JP`, `pt-BR`, `ca-ES`, `tr-TR`, `zh-CN`, `zh-TW`) and opens external links in the default system browser via `tauri-plugin-opener`.

## Download & Installation

Pre-built Windows x64 binaries are available on the **[Releases](https://github.com/ReinQQ/plaza/releases)** page:

- **Portable executable:** `nightwave-plaza-desktop.exe` (~5.0 MB) вЂ” run directly without installation.
- **Installer:** `Nightwave Plaza_1.0.1_x64-setup.exe` (~2.6 MB) вЂ” NSIS per-user Windows installer.

### Requirements
- **Windows 10 / 11 (x64)**
- **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11 and updated Windows 10 systems; the NSIS installer downloads the WebView2 bootstrapper automatically if needed).

## Building from Source

### Prerequisites
- [Rust](https://www.rust-lang.org/tools/install) with the **MSVC (`x86_64-pc-windows-msvc`)** toolchain and Visual Studio C++ Build Tools
- [Node.js](https://nodejs.org/) (v20+) and `npm`
- **Microsoft Edge WebView2 Runtime**

### Steps

```bash
# Install frontend dependencies
npm install

# Run in development mode (Vite + Tauri)
npm run tauri dev

# Build local bundle, portable .exe, and NSIS installer
npm run tauri build
```

Release artifacts are output to:
- `src-tauri/target/release/nightwave-plaza-desktop.exe`
- `src-tauri/target/release/bundle/nsis/Nightwave Plaza_1.0.1_x64-setup.exe`

## Project Structure

```text
src/
  app/
    api/          # Axios client & Rust proxy adapter
    bridge/       # Tauri v2 desktop bridge (window sizing, tray, media sync, opener)
    components/   # Retro Windows 95 UI & player components
    composables/  # Audio player, visualizer, windows manager, auth, settings
    services/     # Socket.IO / Reverb / REST now-playing sync
    views/        # Desktop & compact shell views
  locales/        # 13 built-in UI translation files
src-tauri/
  src/
    api_proxy.rs  # Allowlisted reqwest proxy for https://api.plaza.one
    lib.rs        # Tauri setup, single-instance plugin, close-to-tray & commands
    smtc.rs       # Windows SMTC & media key integration (souvlaki)
    state.rs      # Shared app state & formatting helpers
    tray.rs       # System tray icon & dynamic context menu
  tauri.conf.json # Window & Windows NSIS bundle configuration
```

## Credits & License

- Built on top of the official Nightwave Plaza frontend repository: [nightwaveplaza/plaza](https://github.com/nightwaveplaza/plaza) ([plaza.one](https://plaza.one)).
- Licensed under the **MIT License** вЂ” see [LICENSE](LICENSE).
