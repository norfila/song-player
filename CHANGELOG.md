# Changelog

## [0.7.0] - 2026-12-29

### Changed

- The Windows version is much smaller: the installer has 12 MB instead of 67. libmpv
  and FFmpeg are built for this app now and only contain what it needs for sound.
  Their source code is offered beside every release.
- FFmpeg 9.1 in the Windows version. It repairs a fault through which a damaged
  Monkey's Audio file could fill the memory (CVE-2026-125104).
- While a song plays, the app saves only the position in it instead of the whole
  library every now and then.
- The bars of the waveform in the seek bar show how loud each part of the song
  is, so that quiet and loud parts can be told apart. Before, they were almost
  equal in most songs.
- Besides the line and the bars, the seek bar can be a smooth waveform, with the
  middle and the treble as shapes of their own.
- A song in the queue can be dragged by its whole row. It leaves the list and
  follows the pointer, and a gap shows where it lands. Escape puts it back.
- The windows for naming a playlist or a queue and the cards of the queues are
  smaller, without the large icon at the top.
- "Playlists" in the sidebar looks like the other entries, so that it is clear it
  can be clicked. A line joins the pinned playlists to it. New playlists are made
  with the plus beside it.
- A right click on a song opens the menu of the song, for all selected songs if
  it is one of them. The menu of the web page (back, reload, print) is gone.
- Colors, font, spacing, import and export of a theme are folded up under
  "Customize theme" in the settings, so that the page is short.
- Two explanations that were not needed are gone: of the seek bar in the settings
  and in "Manage playlists".
- Selected songs can be added to playlists, marked as favorites and removed from
  the playlist with the buttons above the list.
- There is a gap between the highlights of songs that stand one below the other.
- Renaming a playlist or a queue has a pencil as its icon, and the arrow back
  stands before the title.

### Fixed

- Songs above the current one in the queue can be moved. Before, the app took
  the move but did not show it.
- Moving a song in a random or sorted queue leaves the other songs where they
  are, and a random order stays on. Before, all songs that were still to come
  changed their places.
- "Remove from playlist" in the menu of a selected song removes all selected
  songs, not only that one.
- In the menus of the title bar, the box around a key has the same space on both
  sides.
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
