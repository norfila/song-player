# Third-party components

The application is licensed under GPL-3.0-or-later. The following native runtimes
are supplied for local development and packaged with the application for Windows
and for macOS. On Linux it uses the libmpv and FFmpeg of the system.
Rust and frontend dependencies additionally retain their respective licenses,
recorded in Cargo.lock/package-lock.json and the upstream packages.

## libmpv / mpv (Windows)

- Upstream: https://github.com/mpv-player/mpv
- Integration: dynamically loaded C client API, not a modified mpv source tree.
- License: mpv is GPL-2.0-or-later by default; some specially configured builds
  can be LGPL. This project treats the supplied third-party build as GPL.
- Native package provider: https://github.com/shinchiro/mpv-winbuild-cmake
- Provider referenced by mpv: https://mpv.io/installation/
- Pinned release: https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261111
- mpv revision: https://github.com/mpv-player/mpv/tree/bcde6b93cc
- Build scripts: https://github.com/shinchiro/mpv-winbuild-cmake/tree/bda10a2
- Build job: https://github.com/shinchiro/mpv-winbuild-cmake/actions/runs/42927840447
- Artifact: `mpv-dev-x86_64-20261111-git-bcde6b93cc.7z`, baseline x86-64.
- Archive SHA256: `273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452`.
- `libmpv-2.dll` SHA256: `88504ee5560942a955405e99dfb5971368e4cf851321f36565bf2a667271db1b`.

The pinned build incorporates FFmpeg and other native dependencies. Source and
build configuration references are listed above; FFmpeg revision:
https://github.com/FFmpeg/FFmpeg/tree/cd4e96eb3 . Each incorporated dependency
retains its license. Bundled mpv license texts are under
`src-tauri/resources/mpv/`. The build manifest records binary provenance.

Before publishing a binary distribution, collect the complete dependency license
inventory and corresponding source/build material for this exact native build.
An upstream source link alone is not presented here as a complete source offer.

## FFmpeg analysis and editing runtime (Windows)

- Upstream: https://ffmpeg.org/
- Pinned Windows x64 package: Gyan FFmpeg 9.0.2 essentials.
- Archive: https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.0.2-essentials_build.zip
- Archive SHA256: `60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba`.
- Executable SHA256: `3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec`.
- Source revision: https://github.com/FFmpeg/FFmpeg/tree/946fcce07b
- License: GPL version 3, with vendor license, build configuration and provenance
  bundled under `src-tauri/resources/ffmpeg/`.
- Setup: `scripts/setup-ffmpeg.ps1` verifies the archive and executable hashes.

This standalone executable supplies loudness analysis, waveforms, preview and
edited-copy export. Playback continues to use the separate libmpv runtime.

## libmpv and FFmpeg (macOS)

`scripts/build-mpv.mjs` builds the library and the program `ffmpeg` from the
sources of their makers, for sound only and without network code.

- mpv 0.36.0: https://github.com/mpv-player/mpv/archive/refs/tags/v0.36.0.tar.gz
- Archive SHA256: `29abc44f8ebee013bb2f9fe14d80b30db19b534c679056e4851ceadf5a5e8bf6`.
- FFmpeg 6.1.7: https://ffmpeg.org/releases/ffmpeg-6.1.7.tar.xz
- Archive SHA256: `bda602e66efa78163a8c6d3280b984f75e680d6fe4d521761fa8d72c816e2e08`.
- License: LGPL-2.1-or-later, both. Nothing that needs the GPL is built in.
- Changes: `scripts/mpv-sound-only.patch` takes the subtitles (libass) out of
  mpv. FFmpeg is used as it is.
- Source: every release for macOS has a file beside it with both archives, the
  patch and the script.

Some of their files come from others. What those ask for is printed in
`THIRD-PARTY-LICENSES.txt`, which is in the app under `Contents/Resources/licenses`.
This software is based in part on the work of the Independent JPEG Group.

## Tauri's library for sounds (Linux)

Tauri puts a finished library of its own, `libgsttauriasset.so`, into the package
for Linux. Through it the window plays the preview of the audio editor, with the
GStreamer of the system.

- Version: 0.0.2, from the packaging tool of Tauri 2.13.1.
- Source: https://github.com/tauri-apps/tauri-gstreamer-plugin/tree/gst-plugin-tauri-v0.0.2
- License: MIT OR Apache-2.0. What it is built from is in `THIRD-PARTY-LICENSES.txt`.

## Rust components

- libloading: ISC, https://github.com/nagisa/rust_libloading
- Lofty: MIT OR Apache-2.0, https://github.com/Serial-ATA/lofty-rs
- rusqlite: MIT, https://github.com/rusqlite/rusqlite
- SQLite (bundled with rusqlite): public domain, https://sqlite.org/copyright.html
- WalkDir: MIT OR Unlicense, https://github.com/BurntSushi/walkdir
- SHA-2: MIT OR Apache-2.0, https://github.com/RustCrypto/hashes
- UUID: MIT OR Apache-2.0, https://github.com/uuid-rs/uuid
- libc (macOS and Linux): MIT OR Apache-2.0, https://github.com/rust-lang/libc

This file documents the native runtimes and principal infrastructure components.
The full list with all license texts comes with every release, in the folder
`licenses` of the installed app.
