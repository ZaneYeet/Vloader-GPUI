Vibecoded internet video downloader built with Rust and GPUI — featuring a **beautiful liquid-glass design**, **~200 MB RAM** footprint, and support for **1,800+ sites** via `yt-dlp`.

# Vloader GPUI

## Highlights

- **~200 MB RAM**: Lightweight native Rust + GPUI desktop app (no Electron/Chromium bloat).
- **1,800+ Sites Supported**: Powered by `yt-dlp` and `ffmpeg` for YouTube, Twitch, Twitter/X, TikTok, Vimeo, Reddit, SoundCloud, and 1,800+ more extractors.
- **Beautiful Design**: Custom WGSL liquid-glass shaders (`vloader-glass`), ambient thumbnail backdrops, spring physics, and a floating glass dock.
- **Built-in Search & Format Inspector**: Search YouTube directly or paste any supported URL, filter by Videos / Live / Shorts, inspect available streams, and download cleanly.

## Screenshots

### Search (`mrbeast`)
![Vloader GPUI search results for mrbeast](screenshots/search-mrbeast.png)

### Home
![Vloader GPUI home screen](screenshots/home.png)

## Architecture

- `crates/vloader-app` — GPUI desktop UI, floating dock, search, downloads, library, and settings views.
- `crates/vloader-glass` — Custom `wgpu` / WGSL liquid-glass shaders, spatial glass primitives, and spring motion.
- `crates/vloader-core` — `yt-dlp` / `ffmpeg` process management, search, inspection, download queue, and storage.
- `crates/vloader-setup` — Windows installer/setup binary.

## Building from Source

```powershell
cargo build --release
```

Place `yt-dlp.exe`, `ffmpeg.exe`, and `ffprobe.exe` in `resources/bin/` (or ensure they are available on your system `PATH`), then run `target/release/Vloader.exe`.
