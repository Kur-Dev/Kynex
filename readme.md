# Kynex Media Player (v0.9.0)

**Kynex** is a minimalist, high-performance **media and stream player** built in **Rust**, focused on **hardware-accelerated playback**, **low resource usage**, and **zero-friction usability**.

**Kynex** plays local video files (`.mp4`, `.mov`, `.mkv`, `.avi`, `.webm`, `.wmv`, and more) as well as online streams and live broadcasts, with configurable GPU/CPU decoding modes, multi-track audio switching, styled subtitles, customizable themes, and integrated live chat.

The **playback engine** is powered by **libmpv** loaded dynamically via FFI, while the user interface is rendered natively on the GPU using **GPUI** (from Zed Industries).

---

## Download (Windows 10 / 11 — v0.9.0)

Pre-compiled **Installer** and **Portable** builds are available on the **[Releases](../../releases)** page:

### Option A — Windows Installer
1. Download `Kynex.Desktop_0.9.0_x64-setup.exe` (or its `.zip` archive) from the latest release.
2. Run the setup wizard (`Inno Setup`) and launch **Kynex**.

### Option B — Portable ZIP
1. Download `Kynex-Desktop-Windows_0.9.0_x64.zip` from the latest release (and `Kynex-Tools-Windows_0.9.0_x64.zip` if you need bundled `yt-dlp.exe`).
2. Extract the archive into any folder.
3. Run `Kynex.exe` (keep `libmpv-2.dll` in the same folder; keep `yt-dlp.exe` in the folder or on `PATH` if you use URL streaming, platform search, or `"Sin cortes"` temporary downloads).
4. Optional: verify integrity against `SHA256SUMS.txt` attached to the release.

---

## Architecture & Engine

Unlike traditional desktop players that copy video frames through the CPU, **Kynex** passes a native OS window handle (`HWND`) directly to `libmpv` (`wid`), allowing the GPU to decode and present frames directly on screen:

- **Zero-Copy Hardware Pipeline (`vo=gpu` + `hwdec=auto-safe`):** Keeps CPU usage minimal and RAM footprint low during HD/Full HD playback, working smoothly even on integrated graphics (Intel UHD, AMD Radeon Vega, or NVIDIA).
- **Decoding & Codec Mode Selector:** Switch between `Automático`, `Hardware D3D11/DXVA2`, `Software/CPU (hwdec=no)`, and `Preferir H.264 (avc1)` from settings or the context menu to avoid `AV1` / `d3d11` black-screen or audio-only issues on older GPUs.
- **Video Surface as a Child Window (`WS_CHILD`):** The video is rendered by mpv inside a child window that lives *inside* the main GPUI window. Moving the window moves the video automatically, and **window capture works** out of the box (for example Discord → *Applications*, or OBS *Window Capture*).
- **Transparent Host Window:** The GPUI window uses a transparent background while a video is playing so the video shows through, with controls, menus, playlist, and chat drawn as native GPUI elements on top.
- **Click-Through Surface (`WM_NCHITTEST` → `HTTRANSPARENT`):** Mouse clicks, movement, and wheel events pass through the video surface directly to GPUI.
- **Resize Sync (`GWLP_WNDPROC`):** Subclasses the host window procedure to listen for `WM_SIZE`, `WM_EXITSIZEMOVE`, and `WM_WINDOWPOSCHANGED` and keep the video surface aligned with the client area.
- **Non-Blocking Worker Thread:** Polls playback state, media tracks (`track-list`), and background tasks asynchronously so UI interactions remain instantaneous.

---

## Features & Controls

### Local Playback, Folders & Resume
- **Broad Format Support:** Open or drag-and-drop `.mp4`, `.mov`, `.mkv`, `.avi`, `.webm`, `.wmv`, and other `libmpv`-supported containers directly onto the window, or use the native file/folder picker (*Abrir archivo* adds only the selected file—playing immediately if idle, or appending to the end of the queue if playback is active).
- **Smart Folder & Mix Playlists:** Load entire folders (with recursive subfolder scanning and natural episode/file sorting), track per-folder progress (`Continuar` vs. `Reiniciar`), load YouTube mixes (`RD...` / `RDMM...`) from both URL and search (**Ver** / **+Lista**), and advance automatically with **Auto-Next**.
- **High-Density Playlist Panel:** Shows ~15 items at a glance without overlapping the bottom control bar, with reliable playlist context-menu actions.
- **Persistent Resume ("Watch Later"):** Automatically saves your playback position across sessions and offers a quick **Reanudar** prompt when reopening Kynex.
- **History & Library:** Persistent playback history, favorites, and quick access to recently watched files and streams.

### Streaming, Search & Live Chat
- **Fast Cold-Start URL Streaming (`yt-dlp`):** Pre-warmed `yt-dlp` cold-start resolution, optimized subtitle options (avoiding ~20–29s parsing freezes), and unified direct-URL vs. search-to-play initialization.
- **Cookie-Free Default & Safe Browser Cookies:** Starts without browser cookies (`Ninguno`) by default to prevent `DPAPI` decryption errors and false `+18` prompts; includes a manual browser selector, Windows shared-file reading (`os error 32` mitigation), and per-session caching so locked/undecryptable browsers aren't retried repeatedly.
- **Live-Aware Quality Selector:** Interactive **quality selector** that stabilizes live HLS streams (Kick/Twitch) and avoids cascading `1080p → 360p` downgrades.
- **Built-in Platform Search:** Search **YouTube**, **Twitch**, and **Kick** with filters directly inside Kynex.
- **Twitch HLS Proxy & "Sin cortes" Mode:** Built-in ad-mitigation support for streams and a temporary **"Sin cortes"** buffered download option for uninterrupted playback.
- **Live Chat & `EN VIVO` Monitor:** Integrated **Twitch & Kick** chat panel with configurable **`32x32` emotes** (automatically cleaned up when closed), plus background **`EN VIVO`** streamer notifications with synced bell/star indicators and toast banners.

### Audio, Subtitles & Controls
- **Interactive Timeline:** Click or drag continuously along the progress bar for fast keyframe scrubbing and exact seek on release.
- **Smart Context Menu & Submenus:** Viewport-aware positioning that flips upward and clamps near window edges so long submenus (*Cookies de navegador*, *Tema*, *Decodificación y códec*) never get clipped.
- **Audio & Subtitles Menu:** Switch embedded audio/subtitle tracks on the fly, disable tracks, load external subtitles (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, `.lrc`), customize **subtitle style presets & fonts**, and keep subtitles cleanly positioned over the bottom black border or above the control bar when visible (`sub-use-margins=no` + dynamic `sub-margin-y`).
- **Volume Boost:** Adjust volume via `↑` / `↓`, mouse wheel, or UI slider from `0%` up to **`200%`**.
- **Customizable Keyboard Shortcuts:** View and remap keyboard shortcuts in the built-in Shortcuts modal (persisted across sessions). Default highlights:
  - `Space`: Play / Pause
  - `←` / `→`: Seek `-10s` / `+10s`
  - `↑` / `↓` or **Mouse Wheel**: Volume control (`0%`–`200%`)
  - `M`: Mute / Unmute
  - `F`: Toggle Fullscreen
  - `ESC`: Close active overlay/menu, or exit Fullscreen
- **Streaming-Friendly:** Share Kynex on Discord via *Applications → Kynex* as well as *Screen* sharing.

### Themes & Live Appearance Editor
- **8 Built-in Themes + Custom Themes:** Switch themes instantly or create, edit, and delete your own custom JSON themes.
- **Real-Time Appearance Editor:** Right-click → *Personalizar apariencia…* to fine-tune colors in **OKLCH / HSV / RGB**, generate color harmonies, randomize palettes, and check **WCAG contrast** live over your video.

---

## Platforms & System Requirements

- **OS:** Windows 10 (1809+) or Windows 11 (`x86_64`)
- **Graphics:** Any GPU supporting DirectX 11 (including integrated Intel HD/UHD 500+ or AMD Vega graphics)
- **Required Runtime Library:** `libmpv-2.dll` (`x86_64`) alongside `Kynex.exe` (included in official releases)
- **Optional for Streaming:** `yt-dlp.exe` alongside `Kynex.exe` or on system `PATH`

### Porting to Linux & macOS

The UI and FFI bindings (`src/mpv_engine.rs`) are largely cross-platform. Supporting **GNU/Linux** or **macOS** requires:

1. Pointing `libloading` in `src/mpv_engine.rs` to `libmpv.so.2` (Linux) or `libmpv.2.dylib` (macOS).
2. Replacing the Win32 surface layer (`src/win_surface.rs`) with an X11 child window (`XCreateSimpleWindow` on Linux) or a native Metal/Cocoa view (macOS). Wayland does not embed external windows the same way and will require `mpv_render_context` or XWayland.

---

## Building from Source

### Requirements

- **Rust** (`stable` toolchain, Edition `2024`)
- **Visual Studio Build Tools** (C++ desktop workload on Windows)
- **`libmpv-2.dll`** (`x86_64`) placed in the project root or target directory (separate download; not part of the source repository)
- **Optional (Installer):** **Inno Setup 6** (`ISCC.exe`) if compiling `installer/Kynex.iss`

### Compile & Run

```powershell
cargo build --release
```

The compiled binary is generated at `target\release\Kynex.exe`.

---

## Known Limitations

- Only one video window per process is supported (the Win32 surface layer keeps its state in global variables).
- Windows only for now.

---

## License & Third-Party Credits

The **Kynex** source code is licensed under the **MIT License** (see `LICENSE`). Media decoding and playback are powered by **[mpv / libmpv](https://mpv.io)** and **[FFmpeg](https://ffmpeg.org)**. The interface uses **[GPUI](https://www.gpui.rs)** from Zed Industries, and online stream resolution uses **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** when invoked by the user. Each dependency keeps its own license; check them before redistributing binaries.

