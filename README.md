# Tapo Controller

<p align="center">
  <img src="docs/screenshot.png" alt="Tapo Controller" width="400">
</p>

<p align="center">
  <strong>A modern desktop app for controlling TP-Link Tapo LED strips</strong>
</p>

<p align="center">
  <a href="https://github.com/BartaG512/tapo-controller/releases/latest"><img src="https://img.shields.io/github/v/release/BartaG512/tapo-controller?style=flat-square" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/BartaG512/tapo-controller?style=flat-square" alt="License"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue?style=flat-square" alt="Platform">
  <img src="https://img.shields.io/badge/tauri-v2-orange?style=flat-square" alt="Tauri v2">
</p>

<p align="center">
  <a href="#features">Features</a> &middot;
  <a href="#installation">Installation</a> &middot;
  <a href="#usage">Usage</a> &middot;
  <a href="#supported-devices">Supported Devices</a> &middot;
  <a href="#development">Development</a>
</p>

---

## Features

- **Color Control** - Full HSV color picker with real-time preview
- **Brightness** - Smooth brightness adjustment (1-100%) that keeps effects running
- **Segment Display** - Live view of each segment's color, with a preview of custom animations (L920/L930)
- **Segment Painting** - Pick a color, a darker shade or Off, then click or drag across segments, or paint them all, also while a motion runs (L920/L930)
- **Undo** - Take back up to 50 strokes with a button or Ctrl+Z
- **Scenes** - Start the 72 built-in scenes of the Tapo app with one click, at the current brightness (L920/L930)
- **Scenes to Designs** - Turn a running scene into a still design to paint on, or a color cycle into one that keeps its motion (L920/L930)
- **Motions** - Make the painted design flicker, breathe, circulate, chase, bloom or stack at 10 speeds (L920/L930)
- **Music (in progress)** - A temporary Music tab that measures how fast the strip takes changes, shows what the app hears from this computer or a microphone, and lines up the lights with the sound (L920/L930)
- **White Temperature** - Warm to cool white (2500K-6500K)
- **Quick Colors** - 8 preset colors for instant access
- **Custom Presets** - Save and apply your favorite color/brightness combinations
- **Multi-Device** - Manage multiple Tapo LED strips from one app
- **Device Discovery** - Scan your local network to find Tapo devices
- **Scheduling** - Automate your lights with time-based schedules
- **Power Control** - Turn on/off with one click
- **Auto-reconnect** - Remembers your devices, connects them on startup and after signing in, and recovers when a strip was off or unreachable
- **Secure Credentials** - Your password is kept in memory, and in your OS keychain only if you tick "Remember me"
- **System Tray** - Runs in background with quick controls (power, brightness)
- **Auto-start** - Optionally launch on system startup
- **Dark Theme** - Modern dark UI with violet accents

## Supported Devices

| Model | Color | Brightness | Temperature | Effects |
|-------|:-----:|:----------:|:-----------:|:-------:|
| L900  |  Yes  |    Yes     |     Yes     |   No    |
| L920  |  Yes  |    Yes     |     Yes     |   Yes   |
| L930  |  Yes  |    Yes     |     Yes     |   Yes   |

Other Tapo light devices may also work but are untested.

## Installation

### Download

Grab the latest release for your platform from the [Releases page](https://github.com/BartaG512/tapo-controller/releases/latest):

| Platform | File |
|----------|------|
| Windows  | `Tapo-Controller-Setup.exe` |
| macOS    | `Tapo-Controller.dmg` |
| Linux    | `Tapo-Controller.AppImage` |

### Build from Source

**Prerequisites:** [Node.js 18+](https://nodejs.org/), [Rust](https://rustup.rs/), [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/)

On Linux, listening to sound also needs the ALSA development files: `alsa-devel` on openSUSE and Fedora, `libasound2-dev` on Debian and Ubuntu. The app reaches PipeWire or PulseAudio without further libraries.

```bash
git clone https://github.com/BartaG512/tapo-controller.git
cd tapo-controller

# Install frontend dependencies
npm install

# Run in development mode (starts both Vite dev server and Tauri)
npm run dev

# Or build a release binary for your platform
npm run build
```

## Usage

1. **Find your device IP** - Open the Tapo mobile app, select your LED strip, go to Settings > Device Info to find the IP address.
2. **Connect** - Launch Tapo Controller, sign in with your Tapo account email and password, then enter the device IP. The password is checked when a device connects. If it was mistyped, sign out and sign in again.
3. **Control** - Adjust colors, brightness, and white temperature using the interactive controls.

You can also use **Device Discovery** to scan your local network instead of entering the IP manually.

### Your Password

The password is never written to a file. With "Remember me" ticked, it is saved in the OS keychain and the app signs you in at the next start. Without it, the app fills in your email and asks for the password. Logging out removes the password from the keychain.

Earlier versions also kept the password in plain text in `data/credentials.json` in the app data folder. The first start of this version deletes that file, after moving the login to the keychain if "Remember me" was ticked.

### Reconnecting

When a strip no longer knows the session, for example after a power cut, the app logs in again once and repeats what it was doing. Saved strips that are not connected are tried every 60 seconds.

A strip locks itself after too many failed logins. If it refuses a login, the app stops trying that strip and says so. The password may have changed, so sign out and sign in again. The Reconnect button makes one new attempt.

### Music (in progress)

The Music tab is a test screen for now:

- **Listen to** *This computer* hears what the default output plays, and follows it when you switch outputs. *Room* uses a microphone. The app listens only while you have pressed Listen, says so clearly, and never stores or sends the sound.
- **Speed test** runs whole-strip pulses, colors moving along the strip, or a motion that changes its speed, for 30 seconds each, and shows how many changes the strip took per second, how long they took and how many failed.
- **Light delay** plays a click every 2 seconds and flashes the strip gently. Move the slider until both come together. The delay is kept for each strip.

While the strip plays a test, the app sends only the newest frame, never more than one at a time, and limits large brightness changes on a quarter of the strip or more to 3 flashes per second. Stopping, the end of a test, quitting from the tray and signing out bring back what the strip showed before. Painting, a color, a scene, the power, the tray or a schedule stops the test instead, and the brightness slider dims it.

### Quick Tips

- **System tray**: Close the window to minimize to tray. Right-click the tray icon for quick power and brightness controls.
- **Presets**: Save a color/brightness combination you like, then apply it with one click.
- **Schedules**: Set your lights to turn on/off at specific times automatically.
- **Multiple devices**: Add more devices from the device list. The app remembers all of them.

## Tech Stack

| Layer    | Technology |
|----------|------------|
| Frontend | React 19, TypeScript, Tailwind CSS, Vite |
| Desktop  | Tauri v2 |
| Backend  | Rust (tokio, serde, keyring, cpal, rustfft) |
| Device API | [tapo](https://github.com/mihai-dinculescu/tapo) crate |
| Icons    | Lucide React |

## Development

### Architecture

```
tapo-controller/
├── src/                   # React frontend (TypeScript)
│   ├── App.tsx            # Main application component
│   ├── segmentAnimation.ts # Estimated motion of custom effects
│   ├── stripChanges.ts    # Sends changes to a strip one at a time
│   ├── music/             # Sound meter, light delay, live output and the music test screen
│   ├── components/        # UI components (TitleBar, SegmentStrip, MotionControls, Scenes)
│   └── styles/            # Tailwind CSS styles
├── src-tauri/             # Tauri + Rust backend
│   ├── src/
│   │   ├── lib.rs         # App setup, tray, reconnect timer
│   │   ├── commands.rs    # Tauri command handlers (IPC API)
│   │   ├── device.rs      # Tapo device abstraction (L900/L920/L930)
│   │   ├── session.rs     # Renews expired sessions, stops after a refused login
│   │   ├── scenes.rs      # Lists and starts the built-in scenes
│   │   ├── segments.rs    # Converts segment data, paints and moves segments
│   │   ├── music/         # Sound input and analysis, fast frame output, flash limit, restoring the lights
│   │   ├── storage.rs     # JSON persistence (devices, presets, schedules)
│   │   ├── scheduler.rs   # Cron-based schedule execution
│   │   ├── discovery.rs   # Local network device scanning
│   │   └── credentials.rs # Login in memory, OS keychain integration
│   ├── vendor/            # Patched tapo crate, see its README
│   └── tauri.conf.json    # Tauri app configuration
├── docs/                  # Screenshots
└── package.json           # Frontend dependencies & scripts
```

### Scripts

```bash
npm run dev          # Start Tauri dev mode (Vite + Rust with hot reload)
npm run build        # Build release binary for current platform
npm run dev:vite     # Start only the Vite frontend dev server
npm run build:frontend  # Build only the frontend
```

## Credits

- [tapo](https://github.com/mihai-dinculescu/tapo) - Unofficial TP-Link Tapo API client for Rust
- [react-colorful](https://github.com/omgovich/react-colorful) - Lightweight color picker component
- [Tauri](https://v2.tauri.app/) - Desktop application framework

## License

MIT License - see [LICENSE](LICENSE) for details.
