# Changelog

Changes to the Lyrics Island desktop app. Each release on GitHub uses its section below as the release notes; releases up to 0.2.1 are described on the [releases page](https://github.com/yoelngl/lyrics-island/releases).

## [Unreleased]

- Pointing at the pill shows previous, play/pause and next bubbles below it (above it when the pill sits low on the screen), flush with its left edge, centred or flush with its right edge to match the pill's side. They wear the pill's glass and hide while the card is open.
- Between lyrics, and for songs without lyrics, the pill shows the song title with the artist in a smaller gray row under it, also on a one-row pill.
- A new release opens an **Update available** popup (once per version). **Update now** downloads the right file from GitHub with a live progress bar and installs it: Linux packages through a password prompt, the AppImage or a home-folder install in place, then the app restarts; Windows runs Setup; macOS opens the disk image. Windows no longer updates silently in the background.
- Fixed: launch at login could stay on but start nothing after the app moved (for example switching from `install.sh` to the `.deb`); the login entry now follows the app.

## [0.3.0] - 2026-12-14

### Lyrics pill
- Drag the pill's bottom edge to switch between 1 row (current line) and 2 rows (current and next line).
- Long lines wrap onto a second row instead of being cut off.
- The pill grows away from the screen edge it sits near: to the right in the left third, to the left in the right third, both ways in the middle. Text follows the same side; the song title is always centred.
- With 2 rows, the title or the last line of a song sits in the vertical middle.
- Keeps 10px from screen edges, also after **Reset positions**, and stays clear of panels and docks. On multi-monitor setups it picks the screen it is closest to.

### Expanded card
- Stays open while a screenshot is taken or the GNOME overview is open (Linux).
- A pointing-hand cursor over clickable controls replaces the hover highlights.
- Fixed: clicking or dragging the progress bar, or clicking a lyric line, could briefly jump back to the old position (Linux).

### Lyrics
- New fallback sources: LastWave and lrc mux.
- QQ Music's Chinese "no lyrics" placeholder is no longer shown for songs that aren't Chinese; the next source is tried instead.

### App
- Follows the system light/dark theme, switching live (Linux).
- Settings has an **About** section with the version and credits, and a **Download update** button when a newer release exists.

### Windows
- Fixed a crash at startup.
- Music playing in browsers is followed by the window title.
- Releases ship only the Setup installer (`…-windows-x86_64-setup.exe`); the portable `.exe` is no longer published.
