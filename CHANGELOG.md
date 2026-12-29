# Changelog

## [Unreleased]

### Changed

- FFmpeg 9.1 in the Windows version. It repairs a fault through which a damaged
  Monkey's Audio file could fill the memory (CVE-2026-125104).
- While a song plays, the app saves only the position in it instead of the whole
  library every now and then.

### Fixed

- With the loudness adjustment on, every song has its own loudness from the
  first moment, also when it begins by itself after another.
- A sound shorter than about 0.2 seconds no longer leaves the player on
  "playing" after it has ended.
- Writing the loudness into several songs goes on when one of them cannot be
  written, and the app names the songs that were left out.
- The search finds "Don't Stop" whichever kind of apostrophe is typed or stands
  in the song. The same goes for quotes and dashes.
- On Windows, a shortcut for the quick search with Y or Z listens to the right
  key on a German keyboard, and all shortcuts show the letters of the keyboard
  that is in use.
- On Windows, the hidden `._` files on a disk that was used on a Mac are no
  longer taken for songs.
- On Windows, waiting for the shortcut of the quick search no longer wakes the
  processor 25 times a second.
- In German the space bar is called "Leertaste" in the shortcuts.

## [0.6.0] - 2026-12-27

### Added

- Song Player for macOS 14.4 or newer, on Apple silicon and Intel: with the menu
  bar, shortcuts with Cmd, media keys and Control Center, opening songs from the
  Finder, and the quick search from other programs. Closing the window does not
  end the music there; the settings can change that.
- Song Player for Linux, as a package for Ubuntu 24.04 and Debian 13 or newer:
  with media keys and the player controls of the desktop, and opening songs from
  the file manager. The quick search works inside the app only. Closing the
  window does not end the music there either.
- A button in the settings makes Song Player the default for music on macOS and
  Linux.
- A portable version for Windows, a zip that needs no installation. It uses the
  same library and settings as the installed one.
- The license texts of everything that is built in come with the app, in the
  folder `licenses`.
- The sidebar can be pulled so narrow that only its icons are left; pointing at
  one shows its name.

### Changed

- A notice says when songs do not play, names the first one and tells whether
  the files were not found. Before, only the settings listed it.
- Playing a song from a list puts the whole list into the queue and starts at
  that song, so the songs before it can be reached too.
- The menu for repeating is narrower and marks the chosen entry by its colour
  alone.
- The sleep timer looks like the other entries in the menus it is in.

### Fixed

- Icons are sharp on screens that show one pixel per point, above all shuffle,
  repeat and pause.
- The songs of a music folder that cannot be read stay in the library, and a
  message names the folder.
- While nothing plays, the app no longer keeps the processor busy, and it saves
  the library only when something has changed.
- A song started by hand has its own loudness from the first moment, even with
  thousands of songs in the queue.

## [0.5.1] - 2026-12-16

### Changed

- Release builds use machine-independent source paths.

## [0.5.0] - 2026-11-16

First public release.

### Added

- Music library: add folders, browse by album or folder, search and sort.
  Folders are rescanned in the background when files change.
- Playback of FLAC, ALAC, MP3, AAC/M4A, Opus, Vorbis, WAV/AIFF, WMA, WavPack
  and APE through libmpv.
- Several queues, each with its own position, shuffle and repeat mode, and a
  sleep timer.
- Playlists and favorites, with M3U/M3U8 import and M3U8 export.
- Now Playing view, Windows media controls, media keys and a tray menu.
- Loudness matching with ReplayGain analysis per track, album or folder, and a
  five-band equalizer with presets.
- Quick search with typo tolerance for tracks and actions, optionally through
  a global Windows shortcut.
- Listening statistics by month, year and all time, stored locally.
- Audio editor that exports a selection as a new FLAC or WAV file.
- Light, Dark and Gold themes, custom themes, German and English, custom
  keyboard shortcuts, and settings backup with import preview.

### Changed

- Names left over from earlier project names were replaced. App data now lives
  in `%APPDATA%\io.github.norfila.songplayer`, and theme and settings exports
  use new format names. Test builds before 0.5.0 are not upgraded in place:
  uninstall them first. Their library, settings and export files are not
  picked up automatically.
