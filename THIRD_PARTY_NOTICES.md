# Third-party components

The application is licensed under GPL-3.0-or-later. The following native runtimes
are supplied for local development and packaged with the application for Windows
and for macOS. On Linux it uses the libmpv and FFmpeg of the system.
Rust and frontend dependencies additionally retain their respective licenses,
recorded in Cargo.lock/package-lock.json and the upstream packages.

## libmpv and FFmpeg (Windows)

`scripts/build-mpv-windows.py` builds the library `libmpv-2.dll` and the program
`ffmpeg.exe` from the sources of their makers, for sound only and without network
code. The program does the loudness analysis, waveforms, previews and exports;
playback uses the library.

- mpv 0.42.0: https://github.com/mpv-player/mpv, LGPL-2.1-or-later.
- FFmpeg 9.1: https://ffmpeg.org/, GPL-2.0-or-later as it is built here
  (`--enable-gpl`). It is in both files, so both are under the GPL as a whole.
- libplacebo 7.387.0: https://github.com/haasn/libplacebo, LGPL-2.1-or-later.
- fast_float: https://github.com/fastfloat/fast_float, MIT (or Apache-2.0 or BSL-1.0).
- zlib 1.4: https://zlib.net/, Zlib.
- Built with llvm-mingw 20261215, https://github.com/mstorsjo/llvm-mingw, whose
  small libraries (libc++, compiler-rt, mingw-w64, winpthreads) end up in both files.
- Changes: `scripts/build-mpv-windows.patch` takes the subtitles (libass) out of
  mpv and one unused file for Vulkan out of libplacebo. The others are used as
  they are.
- Checksums: of the archives and the finished files in the script, and beside the
  files in `src-tauri/resources/mpv/build-manifest.json` and
  `src-tauri/resources/ffmpeg/BUILD.txt`.
- Source: every release for Windows has a file beside it with all five archives,
  the patch and the script.

Some of their files come from others. What those ask for is printed in
`THIRD-PARTY-LICENSES.txt`, which is in the folder `licenses` of the app.
This software is based in part on the work of the Independent JPEG Group.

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
