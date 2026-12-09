# Contributing to Kynex Media Player (`v0.9.0`)

Thank you for your interest in contributing to **Kynex**! Because this project prioritizes **GPU-accelerated playback**, **low resource usage**, **clean modular code**, and **user security**, please follow these guidelines before submitting a Pull Request.

---

## Core Architecture Rules

1. **Keep the Native Window Pipeline (`wid`):** Do not replace native window handle rendering with CPU frame-copying crates (such as `image` or `ffmpeg-next` frame readbacks).
2. **Keep `mpv` Polling & Network I/O Off the UI Thread:** Periodic `get_property` calls, `yt-dlp` invocations, stream searches, live chat connections, and `EN VIVO` checks must run in background threads or async tasks—never inside GPUI's `Render` loop.
3. **Use Non-Blocking Dialogs:** Always use GPUI's asynchronous `cx.prompt_for_paths` rather than blocking modal dialogs inside mouse events.
4. **Keep the Video Surface a `WS_CHILD` of the Main Window:** The video `HWND` must stay a child window of the GPUI window (see `src/win_surface.rs`). Do not revert to a separate `WS_POPUP` window or `SetWindowRgn` cutouts, or window-capture tools (Discord → *Applications*, OBS *Window Capture*) will stop capturing the video.
5. **Overlays Are Plain GPUI Elements:** Controls, track menus, playlists, history, chat, modals, and the theme editor are drawn on top of the video as normal GPUI elements. Keep the root background transparent while `has_media` is true.
6. **Stay Modular:** Place UI views/components under `src/ui/` and domain logic in dedicated modules rather than bloating `src/main.rs`.

---

## Security & Pull Request Policy

- **Source Code Only:** Pull Requests must contain plain-text source files only (`.rs`, `.toml`, `.md`, `.iss`, etc.). Never commit compiled binaries (`.exe`, `.dll`, `.so`, `.bat`, `.ps1`) or local packaging folders (`scripts/`, `dist_zips/`, `target/`).
- **User-Initiated Network & Subprocess Policy:** Kynex supports local playback as well as opt-in online features (URL streaming via `yt-dlp`, YouTube/Twitch/Kick search, live chat, and `EN VIVO` channel monitoring). Any PR adding or modifying network requests or `yt-dlp` subprocess calls must:
  - Be strictly user-initiated or explicitly configured by the user (zero telemetry, tracking, or hidden background beacons).
  - Avoid arbitrary shell execution (pass arguments safely without shell interpolation).
  - Clean up temporary files (such as cached chat emotes or temporary `"Sin cortes"` buffers) on close.
- **Keep Dependencies Minimal:** Avoid adding heavy crates unless strictly necessary, and verify license compatibility.

---

## How to Submit Changes

1. Fork the repository and create a new branch (`git checkout -b feature/your-feature`).
2. Build in release mode (`cargo build --release`) with zero compiler errors and zero warnings, and run through the manual checklist below.
3. Open a Pull Request describing what your change does, which modules it touches, and how you tested it.

### Manual Test Checklist

Run these on Windows before opening a PR (see `dev_notes.md` for details):

- **Local Playback & Folders:** Open single video files (confirming it appends to the queue without interrupting active playback) and a folder with subfolders; confirm playback, natural sorting, *Auto-Next*, and *Continuar / Reiniciar* behavior.
- **Decoding & Subtitles/Audio:** Test decoding/codec modes (`Automático`, `Hardware D3D11/DXVA2`, `Software/CPU`, `Preferir H.264`), confirm embedded/external subtitles appear with proper margins, and verify audio tracks/volume (`0%–200%`) + mute.
- **Shortcuts, Context Menu & Windowing:** Test custom/default keyboard shortcuts, smart context-menu/submenu positioning near the bottom edge, playlist context-menu actions, resize, maximize, minimize/restore, and fullscreen (`F` / `ESC`).
- **Window Capture:** Share the window on Discord via *Applications → Kynex* and via *Screen*; the video must be visible in both.
- **Themes & Persistence:** Open *Personalizar apariencia…*, create/edit/delete a custom theme, and verify themes, history, resume positions, decoding mode, and shortcuts persist across restarts.
- **Streaming & Chat (if touched):** Test cold-start direct URL playback and YouTube mixes (`RD...` / `RDMM...`), live-stream quality stability (Twitch/Kick), cookie-free startup and manual browser-cookie selection, live chat with emotes, `EN VIVO` notifications, and confirm temporary files are cleaned up on close.