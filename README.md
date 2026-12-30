# Song Player

Local audio player for Windows, macOS and Linux, version **0.7.0**. Tauri 2 and
React provide the interface; Rust manages playback, library, playlists and
queues. Native audio output is handled by libmpv. Audio files stay where they
are stored.

![Song Player library view with the active queue and the player bar](assets/library.png)

## Features

- **Library**: add music folders, browse by album or folder, search and sort;
  folders are rescanned in the background when files change.
- **Broad format support** through libmpv, including FLAC, ALAC, MP3, AAC/M4A,
  Opus, Vorbis, WAV/AIFF, WMA, WavPack and APE.
- **Several queues**, each with its own position, shuffle and repeat mode;
  reorder entries, play next, and pause by sleep timer.
- **Playlists and favorites**: pin playlists to the sidebar, give them an icon
  or image, import M3U/M3U8 and export M3U8.
- **Now Playing view** with cover and controls, plus the media controls of the
  system, media keys and a tray menu.
- **Loudness matching and equalizer**: ReplayGain analysis per track, album or
  folder, and a five-band equalizer with presets.
- **Quick search** with typo tolerance for tracks and actions, on Windows and
  macOS optionally from any other program through a global shortcut.
- **Listening statistics** by month, year and all time. The history stays
  local, can be exported or deleted, and recording can be turned off.
- **Audio editor**: select a part on the waveform, preview it and export it as
  a new FLAC or WAV file. The source file is never overwritten.
- **Themes and languages**: Light, Dark, Gold and custom themes, German and
  English, custom keyboard shortcuts, and settings backup with import preview.

## Screenshots

| Now Playing | Themes: Light, Dark and Gold |
| --- | --- |
| ![Now Playing view with cover and playback controls](assets/now-playing.png) | ![The library view sliced into the Light, Dark and Gold themes](assets/themes.png) |

The screenshots show demo data.

## Install

From the [latest release](https://github.com/norfila/song-player/releases/latest).
There is no automatic updater. To update, install the newer version the same
way; your library, playlists and settings are kept.

**Windows** (64-bit, tested on Windows 11), one of the two. They hold the same app
and use the same library and settings, which are in your user profile:

- **Installer**, `song-player-<version>-windows-x64-setup.exe`: run it. It
  installs for your user account only and offers Song Player to Windows for
  music files.
- **Portable**, `song-player-<version>-windows-x64-portable.zip`: extract it
  completely and start `song-player.exe` in the folder. The other folders beside
  it belong to it. Windows does not offer this version for music files by itself.

The files are not signed, so Windows may warn before the first start: choose
**More info**, then **Run anyway**. The app needs Microsoft's WebView2, which
Windows 11 includes; if it is missing, the installer downloads it. For the
portable version, get it from Microsoft.

**macOS** (14.4 or newer, Apple silicon and Intel):

1. Open `song-player-<version>-macos-universal.dmg` and drag Song Player into
   the Applications folder.
2. Start it. macOS blocks the first start, because the app is not registered
   with Apple. Click **Done**, not **Move to Trash**.
3. Open System Settings → Privacy & Security, scroll down and click **Open
   Anyway**. This is needed once for each version you download.

It was tried on macOS 27 with Apple silicon, but not on an Intel Mac or an older
macOS.

**Linux** (Ubuntu 24.04, Debian 13 or newer):

- `-linux-x64.deb` is for most computers, `-linux-arm64.deb` for those with an
  ARM processor.
- Install it from the folder it is in, for example:
  `sudo apt install ./song-player-<version>-linux-x64.deb`

It was tried on Ubuntu 24.04 with an ARM processor, in a virtual machine.

## Your data and removing the app

Song Player keeps its data in your user account:

- **Windows:** library, playlists, settings and listening history in
  `%APPDATA%\io.github.norfila.songplayer`. Covers and the window's working files are in
  `%LOCALAPPDATA%\io.github.norfila.songplayer`.
- **macOS:** library, playlists, settings and listening history in
  `~/Library/Application Support/io.github.norfila.songplayer`. Covers are in
  `~/Library/Caches/io.github.norfila.songplayer`. The window's working files are there and
  in the folder of the same name in `~/Library/WebKit`. macOS keeps a small file with
  that name in `~/Library/Preferences`.
- **Linux:** library, playlists, settings, listening history and the window's working
  files in `~/.local/share/io.github.norfila.songplayer`. Covers are in
  `~/.cache/io.github.norfila.songplayer`.

To remove the app:

- **Windows, installer:** uninstall it in Windows' settings under Apps. The
  uninstaller offers to delete both folders above as well.
- **Windows, portable:** delete its folder.
- **macOS:** quit Song Player and move it from the Applications folder to the Trash.
- **Linux:** `sudo apt remove song-player`

Your data stays unless you delete it too, so a later installation can use it again.
ReplayGain tags written into your music files and files you exported stay where they are.

## Build from source

Requirements for a fresh checkout:

- Node.js 22.12 or newer and npm.
- Rust 1.94 or newer.
- **Windows**: the Rust target `x86_64-pc-windows-msvc`, Visual Studio Build
  Tools with **Desktop development with C++**, MSVC and a Windows SDK, and the
  Microsoft Edge WebView2 Runtime for the Tauri interface. libmpv and FFmpeg are
  built once inside the Windows Subsystem for Linux (`wsl --install -d Ubuntu`), which
  needs `sudo apt install gcc make patch xz-utils python3-pip` there.
- **macOS**: Xcode's command line tools (`xcode-select --install`) and Python
  3.10 or newer, which is needed once to build libmpv.
- **Linux**, with the package names of Ubuntu and Debian: `build-essential
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev libdbus-1-dev libmpv2
  ffmpeg`.

The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) describe
how to install the tools for each system. The Node requirement matches the
[Vite](https://vite.dev/guide/) version used here.

In the project directory, on Windows in PowerShell:

```powershell
npm install
wsl python3 scripts/build-mpv-windows.py
npm run desktop
```

On macOS:

```sh
npm install
node scripts/build-mpv.mjs
npm run desktop
```

On Linux only `npm install` and `npm run desktop`; libmpv and FFmpeg come from
the system.

In a project that is already set up, `npm run desktop` is enough. The command
uses an existing local toolchain automatically. `npm run desktop:build` creates
the package for the current platform.

The first Rust build downloads its Cargo dependencies. Tauri starts the Vite
development server automatically. `npm run dev` alone shows the interface in
the browser; real audio playback and file access need the desktop window.

If a project-local Rust/MSVC toolchain was set up under `.tools` on Windows, it
can be used through the helper:

```powershell
powershell -File .\scripts\desktop.ps1 dev
```

Or for several commands in the same PowerShell session:

```powershell
. .\scripts\toolchain.ps1
npm exec -- tauri dev
```

The helpers detect existing local tools; they do not install a toolchain.
`.tools` is not distributed with the source code. Without local tools they use
the regularly installed toolchain.

## libmpv and FFmpeg

libmpv plays the songs. A separate FFmpeg program does the analysis, the
waveform, and the preview and export of the audio editor.

**Windows**: `scripts/build-mpv-windows.py` builds libmpv 0.42.0 and FFmpeg 9.1
from their sources, for sound only. It runs on Linux or inside the Windows
Subsystem for Linux and takes about a minute after the first download (about 105 MB,
mostly the compiler). Everything it downloads is checked against recorded SHA256
values, and so are the two finished files, which come out the same every time.
They are placed under `src-tauri/resources/mpv/` and `src-tauri/resources/ffmpeg/`,
with notes on what they were made from, and are packaged with the app.

**macOS**: `scripts/build-mpv.mjs` builds libmpv 0.36.0 and FFmpeg 6.1.7 from
their sources, for Apple silicon and Intel and for sound only. It takes a few
minutes. The sources and three small build tools are downloaded into
`target/mpv/` and checked against recorded SHA256 values. The result is in
`src-tauri/macos/runtime/` and is packaged with the app.

**Linux**: the app uses the libmpv and FFmpeg of the system, and its package
asks for both.

A compatible libmpv of your own can be specified through
`SONG_PLAYER_MPV_PATH`, either as a library file or as a folder, and on macOS and
Linux an FFmpeg program through `SONG_PLAYER_FFMPEG_PATH`. On Windows the bundled
libmpv takes precedence.

License notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Testing

```
npm run typecheck
npm run build
npm run test:ui
npm run test:locales
cargo test --workspace
```

With a local toolchain under `.tools`, run `. .\scripts\toolchain.ps1` first,
also for the release below.

The tests that play and edit songs are ignored by default because they need
libmpv and FFmpeg. Once both are set up, they run without sound on the speakers:

```
cargo test --workspace -- --include-ignored
```

They read, cut and play a small sound file of every kind the app offers. On
Linux one of them needs the German number format (`sudo locale-gen de_DE.UTF-8`).

## Building the files for a release

```
npm run release
```

This makes what is offered for download, for the system it runs on, in
`target/publish/files`, with the license texts of everything that is built in:

- **Windows**: an installer and a portable zip, and the source code of libmpv and
  FFmpeg that has to be offered with them. The first build may download the NSIS build tools.
- **macOS**: a disk image for both kinds of processor, and the source code of
  libmpv and FFmpeg that has to be offered with it. It needs Rust's parts for
  both: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- **Linux**: a package for Debian and Ubuntu, for the kind of processor it is
  built on. It runs on the system it was built on and newer ones.

## Separate test profile

By default Song Player uses the platform-specific Tauri directories for app
data and cover cache. The database is named `song-player.sqlite`. For a test with
separate settings and library, close a running Song Player first. On Windows:

```powershell
$env:SONG_PLAYER_DATA_DIR = Join-Path (Get-Location) '.tmp\test-profile'
powershell -File .\scripts\desktop.ps1 dev
```

The test profile creates the database and `covers/` in the given folder. The
variable applies to the current shell and its child processes. To return to the
normal profile:

```powershell
Remove-Item Env:SONG_PLAYER_DATA_DIR
```

On macOS and Linux it applies to this one start:

```sh
SONG_PLAYER_DATA_DIR="$PWD/.tmp/test-profile" npm run desktop
```

## Status and limits

Song Player was made on Windows; macOS and Linux came later and have been tried
less. What is different there:

- On macOS closing the window does not end the music. The settings can change
  that.
- On Linux the quick search cannot be opened from other programs, and which
  formats play depends on the libmpv and FFmpeg of the system.
- To open music by double-click, use **Settings → General → Default audio
  player**. macOS asks once for each format, so the button there covers the usual
  ones and those in your library; the app has to be in the Applications folder.
  To go back, choose another app in the Finder (**Get Info → Open with**) or in
  the file manager on Linux. Only on Windows the app also reminds you of it.

Crossfade, general tag editing, A–B loops and weighted shuffle strategies are
not implemented yet. Bit-perfect audio output is not guaranteed. Format
support, gapless playback and device behaviour also depend on the specific
engine build and audio device.

Settings files contain neither music files nor playlist images, favorites or
listening history; the history has its own export. Automatically relocating
moved tracks uses only unambiguous content checksums of missing files, no
guessed metadata.

Version 0.5.0 renamed the internal identifiers left over from earlier project
names. The app data now lives under `io.github.norfila.songplayer`, and theme
and settings exports use the formats `song-player-theme` and
`song-player-settings`. Builds before 0.5.0 are not upgraded in place, and
their data folder and export files are not picked up automatically.

## Privacy

Song Player makes no internet connections of its own. The library, playlists,
settings and listening history stay on your computer. Details are in the
[privacy policy](https://norfila.com/apps/song-player/privacy/).

## License

Song Player is licensed under the GNU General Public License, version 3 or
later; see [LICENSE](LICENSE). The bundled libmpv and FFmpeg runtimes and other
third-party components keep their own licenses, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
