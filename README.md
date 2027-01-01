# NORAIL

Monochrome top status bar for Windows 11 inspired by Nothing OS and YASB.
Built with Rust, Tauri v2, Win32 API, and TypeScript. No Python runtime, no blur, no shadows, no animations.

## Visual System

- Dark theme (default): `#000000` bar, `#141414` surfaces, `1px solid #2C2C2E` borders, `#F5F5F7` text
- Light theme: `#F4F4F6` bar, `#FFFFFF` surfaces, `1px solid #E5E5EA` borders, `#111111` text
- Single accent: `#D71921` (active workspace, mute indicator, active toggles, power confirmations)
- Typography: circular dot-matrix SVG grid for clock and large numbers, local `JetBrains Mono` for labels

## Features

- Frameless always-on-top bar (`36 px` default) excluded from `Alt + Tab` and taskbar
- Screen edge reservation via `SHAppBarMessage` with cleanup on exit
- Auto-hide in fullscreen and borderless games via direct Win32 `ShowWindow` (`SW_HIDE` / `SW_SHOWNA`), ignoring `Alt + Tab` and Windows shell overlays
- Live system data via Win32 / Core Audio: workspaces, foreground window title, CPU rhythm bars, CPU/RAM usage, volume and click-to-mute, keyboard layout (`RU` / `EN`), clock
- Left system menu (MyDockFinder-style groups): About This PC window with real hardware info, Settings, Microsoft Store, Task Manager, config editor, Sleep, Restart, Shut Down, Lock, Sign Out
- Right clock popover: Dark/Light theme, `24 px` background grid toggle, matrix density (`1` / `2` / `3`), AppBar reservation toggle, open `config.json`, exit
- Hot reload on `config.json` save

## Config

Place `config.json` next to the executable (or in the project root in dev mode):

```json
{
  "height": 36,
  "paddingX": 12,
  "gap": 8,
  "theme": "dark",
  "matrixDensity": 3,
  "showGrid": true,
  "reserveAppBar": true,
  "modules": {
    "left": ["brand", "workspaces"],
    "center": ["activeWindow", "rhythm"],
    "right": ["cpu", "ram", "volume", "language", "clock"]
  }
}
```

## Build & Run

Requirements: Windows 11, Node.js, Rust toolchain, WebView2 runtime, Visual Studio C++ Build Tools.

```bash
npm install
npm run tauri dev
```

Release binary:

```bash
npm run tauri build
```

Output executable is placed in `src-tauri/target/release/`.
