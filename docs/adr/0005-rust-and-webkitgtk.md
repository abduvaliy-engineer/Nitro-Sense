# Rust and WebKitGTK instead of Electron

Supersedes [0001](0001-electron-not-tauri.md). From 1.0.0 NitroSense for Linux is two Rust programs: `nitrosense`, the
background part (hardware, App Sync, the mode-change flash, settings), which never loads a toolkit and uses about 9 MB
of memory; and `nitrosense-ui`, the window, which shows the same `app/renderer` pages in WebKitGTK and runs only while
it is open. They talk over a Unix socket. Electron kept about 300 MB in memory all the time, because the app keeps
running in the background for App Sync, and needed the distribution's Electron, which not every distribution ships.

## Considered Options

- **Stay on Electron**: pixel-identical to NitroSense's Chromium, but the always-running background part cost about
  300 MB and depended on a packaged Electron.
- **Electron window, small background part**: keeps Chromium for the window, but still needs Electron installed.

## Consequences

- The window renders with WebKitGTK, so pages need WebKitGTK fixes now and then (for example menus animate a frame at
  a time, because WebKitGTK showed a CSS animation's first frame again at its end).
- The installer builds the app with the distribution's cargo, so dependencies must build with Debian 13's Rust 1.85
  (checked in CI).
- The .deb, .rpm and AUR packages of the Electron app were dropped until they are rebuilt for this one.
