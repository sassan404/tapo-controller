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

- **Now on the Strip** - One panel, whatever tab is open, says what the strip shows and whether it needs the app, and holds the power, brightness, Back, Stop, Save and Adjust
- **Color Control** - Full HSV color picker with real-time preview
- **Brightness** - Smooth brightness adjustment (1-100%) that keeps effects running
- **Live Strip** - Live view of each segment's color, with a preview of custom animations (L920/L930)
- **Segment Painting** - Pick a color, a darker shade or Off, then click or drag across segments, or paint them all, also while a motion runs (L920/L930)
- **Undo** - Take back up to 50 strokes with a button or Ctrl+Z
- **Scenes** - Start the 72 built-in scenes of the Tapo app with one click, at the current brightness (L920/L930)
- **Extra Scenes** - 20 more scenes from the app, such as Lava, Northern Lights and Confetti, built as smooth gradients or blocks of color (L920/L930)
- **Surprise Me** - Let the app invent a still, moving, ever-changing or over-time scene of colors that suit each other, with a gentle motion most of the time; in the Gallery it follows the filter (or picks one of your scenes, or invents a music style and colors without changing what the app listens to). Advanced options choose how the colors are chosen or a color to build on, the motion, a speed range and calm or vivid colors. In the Studio it also invents a design to paint on, a style and colors for the music, and another show for a song (L920/L930)
- **Ever-changing Scenes** - Waves, Twinkle, Candle, Lava Lamp, Aurora and Rain, which the app draws a few times per second in the colors of another scene, gently and within the flash limit, and which stop with Stop or when the window closes, leaving their last frame on the strip (L920/L930)
- **Scenes Over Time** - Sunrise and Sunset over 10, 20 or 30 minutes, Sunset optionally turning the strip off at the end, and Drift, which moves to a neighboring palette every 2 minutes with a slow breathe (L920/L930)
- **My Scenes** - Save what the strip shows, a surprise, or an ever-changing or over-time scene with its settings under a name, then start, rename or delete it; saved scenes fit strips with any number of segments and also give colors to the music (L920/L930)
- **Scenes to Designs** - Turn a running scene into a still design to paint on, or a color cycle into one that keeps its motion (L920/L930)
- **Motions** - Make the painted design flicker, breathe, circulate, chase, bloom or stack at 10 speeds (L920/L930)
- **Music** - Lights that follow what this computer plays or a microphone hears, in nine styles and your own colors, a random palette or the colors of a scene, your design or one of your saved scenes, with a calibrated light delay. Starting music while a show plays replaces the show (L920/L930)
- **Play** - Lights without music: your colors hold, blink or blend at your speed, with an echo of the color before, a gentle tremble, and keys or pads to play them like an instrument, also over the music (L920/L930)
- **Music Looks** - Start music with one click in one of eleven ready-made looks, or save your own style, colors and sliders under a name (L920/L930)
- **Light Shows** - Get a show designed for any song, or play a Beat Saber map that you downloaded from BeatSaver, with the lights on the strip in time with the song (L920/L930)
- **Show Editor** - Save shows under a name, change them on a timeline with the song's waveform and beats, tap along, and add notes from a MIDI file
- **White Temperature** - Warm to cool white (2500K-6500K)
- **Quick Colors** - 8 preset colors for instant access
- **Multi-Device** - Manage multiple Tapo LED strips from one app
- **Device Discovery** - Scan your local network to find Tapo devices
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

On macOS, `npm run dev` puts the debug binary in `src-tauri/target/debug/Tapo Controller.app`, signs it with `APPLE_SIGNING_IDENTITY`, an Apple Development identity if one exists, or a local self-signed code-signing certificate, and launches it through LaunchServices. If no local certificate exists yet, the first `npm run dev` creates it in the login keychain automatically; no key, certificate or password is kept in this repository, and trust settings are not changed. `npm run setup:mac-signing` does the same setup explicitly, for example if the keychain was locked. The Dock and Privacy & Security therefore see **Tapo Controller**, not the terminal, and macOS remembers the permissions across restarts and Rust rebuilds. If creating or using the certificate fails, it signs ad-hoc and prints one line saying that permissions may be asked for again, with the setup command to fix it. The release build uses the hardened runtime and `src-tauri/Entitlements.plist` for audio input; the dev bundle does not use the hardened runtime.

## Usage

1. **Find your device IP** - Open the Tapo mobile app, select your LED strip, go to Settings > Device Info to find the IP address.
2. **Connect** - Launch Tapo Controller, sign in with your Tapo account email and password, then enter the device IP. The password is checked when a device connects. If it was mistyped, sign out and sign in again.
3. **Control** - Adjust colors, brightness, and white temperature using the interactive controls.

You can also use **Device Discovery** to scan your local network instead of entering the IP manually.

### Trying It Without a Strip

**Use a virtual strip**, on the sign-in, Devices and Add device screens, adds a pretend L930 with 50 segments. It needs no strip, network or Tapo account, and Gallery, Paint, Music, Play and shows all work with it. It is marked **Virtual**.

**Large view** opens a window with its glowing segments, which stays in front of the app. It shows what the strip was really sent, and how many changes per second it takes: about 7 to 8, like a real L930.

It cannot show how real LEDs look, or real network delays. Motions that the strip runs by itself are estimated or not shown, as its timing is unknown. The virtual strip starts again as a warm white each time the app starts, and logging out removes it.

### Your Password

The password is never written to a file. With "Remember me" ticked, it is saved in the OS keychain and the app signs you in at the next start. Without it, the app fills in your email and asks for the password. Logging out removes the password from the keychain.

Earlier versions also kept the password in plain text in `data/credentials.json` in the app data folder. The first start of this version deletes that file, after moving the login to the keychain if "Remember me" was ticked.

### Reconnecting

When a strip no longer knows the session, for example after a power cut, the app logs in again once and repeats what it was doing. Saved strips that are not connected are tried every 60 seconds.

A strip locks itself after too many failed logins. If it refuses a login, the app stops trying that strip and says so. The password may have changed, so sign out and sign in again. The Reconnect button makes one new attempt.

### Logs

The app keeps a short history of its logs on disk, so that a failure can be looked at afterwards without starting the app in a special way.

- **Where:** the app's log folder — `~/Library/Logs/com.bartag.tapo-controller` on macOS, `%LOCALAPPDATA%\com.bartag.tapo-controller\logs` on Windows, and `~/.local/share/com.bartag.tapo-controller/logs` on Linux.
- **How big:** one file holds at most 2 MB, and the five newest files are kept, so the history never grows past about 10 MB.
- **What is hidden:** MAC addresses, the strip's device, hardware, firmware and OEM IDs, Wi-Fi names, nicknames, email addresses, passwords and session tokens are replaced with `[hidden]` before anything is written. IP addresses, model names and firmware versions are kept, as they help to find problems.
- **Detailed logging:** open **Settings → Logs** and switch on **Detailed logging**. It writes the strip's replies, with private values hidden in every written line, and turns itself off after an hour or when the app restarts. Skipped messages are not written; repeated ones are counted; errors are never skipped. Old log lines without a time are removed on start, and stop reasons are logged (Stop, another look, window closing, quitting, strip lost).

The **Logs** screen shows the newest lines first, can filter errors, warnings or information and search, refreshes by itself while open, and can copy the logs, save a copy, or clear the history.

### Now on the Strip

The panel shows what is on the strip, whatever tab is open: the live strip, its name, its colors by name, its motion and speed, and whether it goes on without the app. One word says how the colors change: **Still**, **Moving** (the strip animates by itself), **Ever-changing** (the app draws it several times a second) or **Over time** (the app changes it every few seconds or minutes). **Back** returns to the look before the last scene, surprise, music look, show, color or white, up to 10 steps until the app closes. A painted stroke has its own **Undo**. Music, shows and scenes that the app draws do not start again: the strip shows their last colors, and the panel says so.

- **What it describes:** scenes, surprises, painted designs, plain colors and whites, music with its style and what it listens to, a show with its song and position, the light delay test, and the step and time left of Sunrise, Sunset and Drift. An effect that the app does not know has the strip's name for it and *Started outside this app*. A built-in scene looks the same whether this app or the phone app started it, so the panel only shows its name.
- **Off, unreachable or login refused:** the panel says so and shows the last known look dimmed. It recovers by itself when the strip answers again.
- **Power** and **Brightness** are only here. **Stop** shows while the app runs something. **Save** keeps the look as a scene, or says why it cannot. **Adjust** opens the colors, the length and the turning off of the running scene, or the settings of the music or show in the Studio.
- **Sound:** while **Music** is open in the Studio, the panel has a meter for what the app hears. It rests and says *Not listening* until music starts, and then shows volume, bass, middle and high with their hits, drums, melody, your own range, build-up, energy, left and right, kick, snare, hi-hat, break, drop, sudden loud moments, pauses, the beat in the bar, mood, note, bass note, chord, key and tempo. Beside the tab it is always complete, right below the strip. On top it is one line, and **More** opens the rest.
- **Layout:** the panel stays on top while the tab scrolls, and moves to the left from 1100 pixels of width, as when the app starts. In a window below 640 pixels of width or 650 of height it is one line, which opens when you click it and stays as you leave it.

### Gallery and Studio

An open strip has two tabs under the panel:

- **Gallery** has everything that is ready to start: **Surprise me**, your scenes, the music looks, your saved shows and all other scenes. One row of filters (All, Mine, Still, Moving, Ever-changing, Over time, With music) shows counts and remembers the last one. The search looks through names, color names and song names, within the filter. **All** starts with your scenes and shows the first 8 of every other group, until you press **Show all**. The menu of a card has **Edit**, which opens a copy in the Studio, **Use with music** for the colors of any scene, and **Rename** and **Delete** for what you saved. A scene of the phone app has **Start painting** instead of Edit, as only its colors can be copied, not its motion. For an ever-changing or over-time scene, use **Adjust** in the panel.
- **Studio** has the tools to make or tune a look: **Color** for one color or white, **Paint** for the segments and their motion, **Play** for lights without music, **Music**, and **Show** for light shows and their editor. It opens with the tool that you used last.

**Surprise me** in the Gallery follows the filter: it invents a scene of that kind, starts one of your own under **Mine**, and picks another style and fresh random colors under **With music**. In the Studio, **Paint** gives every segment an invented color, which you can paint on and take back with **Undo**, and keeps a running motion. In **Music** it picks another style and a fresh random palette, and starts the music if none plays, without changing the sliders or what the app listens to. In **Show** it designs another automatic show for the open song with the chosen show colors.

### Play

**Play** in the **Studio** needs no music. **Start** begins with your colors, and everything can change while it runs. The app remembers the settings:

- **Letters** (A, S, D, F, G, H, J, K) play your colors on the whole strip, spreading from the middle. **Numbers** 1 to 5 play a fifth of the strip in the last color. Clicking or touching the pads does the same.
- **Hold** keeps a color until you play or pick another. **Blink** goes dark between the colors. **Blend** turns each color into the next. While it blinks or blends, a played color shows as long as you hold it and then fades.
- **One color** lights the whole strip, and **Side by side** shows all colors, which move on by one.
- **Speed** goes from 6 to 150 colors a minute, and **Tap the beat** sets it. **Sharp ↔ Smooth** sets how suddenly the colors come and go.
- **Echo** lets the color before fade slowly, for up to 4 seconds. **Tremble** makes the colors shake gently, with its own speed. **Vividness** makes them paler or stronger.

Play goes on while the window is hidden, and **Stop** brings the earlier lights back.

### Music

Open a strip and choose **Music** in the **Studio**. Everything is preselected, so **Start** works at once. It replaces a show that plays. The tool has five parts: **Listen** (Start, Stop, Surprise me, what to listen to, saving and the light delay), **Detect** (what counts as a beat or a hit), **Colors**, **React** (the style and how the lights and colors change) and **Play along**. What the app hears is in the panel *Now on the strip*, right below the strip. A **?** beside a setting explains what it does and what its values change: point at it, reach it with the keyboard, or click it to keep it open:

- **Listen to** *This computer* hears what the default output plays, and follows it when you switch outputs. It ignores the background-noise check, so steady music does not count as noise, and tolerates quiet moments of about half a second between hits. *Room* uses a microphone, which you can choose below it.
- **Style** *Pulse* brightens the colors on the beat and fades them until the next. *Level* fills the strip from the center as the music gets louder. *Flow* lets the colors drift, faster with livelier music. *Spectrum* blends 3, 8 or 16 frequency bands along the strip; 3 bands are the bass, middle and high as before. *Wave* sends the next palette color along on each beat. *Ripple* sends a soft ring on a beat. *Trail* moves recent volume, bass, middle or high sound along the strip. *Sparkle* lights random segments on high hits. *Drums* puts bass hits in the middle, middle hits beside them and high hits at the ends. The picker groups them into *On the beat*, *With the sound* and *On drum hits*, and each says what it does and what music it suits. A small strip on each card shows the pattern in your colors with a made-up beat, also before **Start**; it stands still if your system asks for less motion. A note tells you when the music has had nothing for 8 seconds that the pattern follows, such as high hits for Sparkle. *Wave*, *Ripple* and *Trail* each keep their own start and speed, and every style keeps its own number of beats for the colors, while **Strength** and **Sharp ↔ Smooth** stay the same for all. **Reset** beside *Adjust* brings the settings of that style back. Below the picker are the settings of the chosen style, then how the colors move, and closed groups under **Fine-tune** for what few songs need. **My rules**, under *Build your own*, lets you decide yourself which sound makes which light, combining the effects in at most 8 rules. The first time, it fills the rules from the chosen style with its color change; switching back to a style keeps the rules for later.
- **My rules** each read as one plain sentence, such as *On each kick drum, flash the whole strip.* or *The louder the music, the more lights turn on across the whole strip.* **Edit** opens a rule with its **Sound**, **What it does** and **Where**, each explained in a line below, and with only the details that it uses. The sounds are in two kinds, with the rarer ones further down the list:
  - *Things that happen*: beat, kick drum, snare drum, hi-hat, drop, sudden loud moment, first beat of a bar, bass, middle and high hits, and a hit in a range that you choose. They flash, send a ring, send the next color along, sparkle, or switch to the next color.
  - *Things that rise and fall*: volume, bass, middle and high sounds, voice and melody, all drums, energy, build-up, a break without bass, low or high sound, note, bass note, chord, a held note, a range that you choose, and the left and right side. They turn on more lights, get brighter, send light along, get brighter while the colors drift, move the colors, or make **Moving patches**: soft spots that wander, grow with the sound and mix their colors where they meet those of another rule. A note, bass note or chord has its own place in the colors.
  - *Equalizer, low to high* shows all parts of the sound side by side, in 3, 8 or 16 parts.

  **Louder hits shine brighter** makes a soft hit dim and a loud one bright, between two limits. A hit counts as loud compared with the strongest ones of the last seconds. While the app predicts the beats, it guesses how loud the next one will be from the last four.

  **A range I choose**, **Hit in a range I choose** and **Held note** have their own **Part of the sound**, so each rule can follow another one: *Deep bass*, *Voices*, *Cymbals*, *Another part* from 20 Hz to 16 kHz, or the one in Detect. A held note has only *Voices* and *Another part*.

  **Held note** grows while one note goes on, such as a long sung "aaa", for 1 to 8 seconds, and fades after it. With *This computer* it listens to the center of the sound, where the singer usually is. A long note of an instrument in the center counts too, and a quiet voice in a full song can be missed.

  **Colors that follow the song**, at the top of **Add rule**, adds three rules at once in your first three colors: patches that grow with the bass, patches that grow with a held note, and spots on each beat, brighter when it is louder. It also turns on **Dark when quiet, white when loud** and sets **Strength** to 100. Your other rules are turned off, not deleted.

  **Add rule** offers ready-made ideas, such as *Flash on the kick*, *Equalizer* or *Burst on the drop*, and **Start from scratch**. Each idea and rule has a small moving strip that shows what it does alone, with a made-up song in your colors.

  A rule lights the whole strip, the center, both ends, one half, or another part from 0 to 100%, if wanted also from the other end. Its color is the one on the strip, white, or one of yours; white needs **White flash on beats**, with a note and a button that turns it on. Where rules light the same place, the brightest shows. Only the order of rules that move colors matters, so only those have **Up** and **Down**. A note says so when all rules only move colors, as the lights then stay dim. **Test** makes the sound of a rule happen once while the music plays; it moves a rule that switches colors one color forward. Each hit does the same and wraps around, and the count keeps going through pauses. The first time, the rules start as the chosen pattern. Colors that move with the notes become a Note rule; moving with the mood has no rule and says so.
- **Colors** has up to 12 color combinations, each with a name: click one to play it, also while music plays, and edit it below. Each uses either **My colors**, up to 8 that you pick from the full color spectrum, or **Ready-made** ones from a list. **Random** in the list lets the app pick a palette of colors that suit each other when the music starts, or again with **New random colors** while it plays. The others are the built-in scenes Disco, Rock, Jazz, Dancing, Electro Dance and Lyric, the brighter sets **Vivid** and **Neon**, your saved scenes, or any scene with **Use with music** in the Gallery. *On the strip now* keeps the colors of your design in their places. **New** starts with other colors, **Duplicate** copies the chosen combination, **Delete** asks first, and the arrows change the order. Changes are kept at once, and a combination keeps its own colors while it uses ready-made ones. **Copy to edit** adds a combination with the ready-made colors as your own, and **Keep these colors** does the same with what Random picked, while music plays. The color editor, also in Play and Show, has buttons for three whites, arrows that change the order of the colors along the strip, and **Undo** for the changes since you opened that palette. A deleted scene falls back to Disco. Starting a music look, **Use with music** and **Surprise me** choose a combination with the same colors, or show a temporary one with a dashed outline. The next one takes its place, with any changes you made in it, unless you press **Keep**. Your own stay as they are.
- **How the colors move** makes the colors themselves react to the sound, in every style except Wave, which uses its own traveling color sequence. *On the beat* moves each lit segment to the next distinct lit color, or turns a gradient by a quarter, every 1, 2 or 4 beats. The change takes a short time set by **Sharp ↔ Smooth**: fully sharp is instant, and otherwise the new color spreads from the center while every segment stays a selected color. The change takes at most 0.9 seconds and finishes before the next one, and older looks without the value change instantly. Wave's **Wave every** choice sets that same 1, 2 or 4 beat interval. Ripple uses the chosen movement when it launches a ring. Above 160 BPM, beat-driven effects follow the visible pulses, which skip every second beat. With Pulse, if flashes are set to come every 2 or 4 beats, the color changes every max(beats per color, beats per flash) beats together with a flash. *With the sound* follows the tone or the loudness: *Low to high* moves the colors along the palette towards the brightest or deepest part with the sound's tone, and *Quiet to loud* does the same with its volume; **Color amount** sets how far they move, up to one color at a time, and they return to their places in silence. *With the notes* moves the colors towards the note's place in the circle of fifths; older looks may use the note's own light instead, and keep it. *With the mood* moves towards the warmest or coolest selected color. Both use **Color amount** too. *Stay* leaves the colors in place. Looked-up colors are not mixed, so they stay clear. Dark segments stay dark. A color set with only one color has nothing to change. While **My rules** is on, the style settings and **How the colors move** are hidden; the rules do their own colors and changes, and **Colors**, **Strength**, **Sensitivity**, **Hit strength**, the beat graph and **My line** stay.
- **Only the chosen colors show:** the music changes which color is where and the brightness, and never mixes in other colors. This also holds for music looks that were saved with other colors allowed. **White flash on beats**, shown with Pulse and My rules, is the exception: it makes Pulse and beat flash rules flash white at the peak. **Brighten the note's color**, under **Finishing touches**, keeps the color closest to the note bright and dims the others.
- **Echo**, **Tremble** and **Vividness**, in **Finishing touches** under **React**, and the keys and pads under **Play along**, are the same as in Play, over the music. In Music nothing mixes: the echo stays on every second segment, and Tremble changes only the brightness. Music looks save these sliders.
- The **Sound** meter shows the volume, bass, middle and high levels and their hits, plus the drum and melody levels. It also shows the strongest note (C, C#, D and so on), the key such as *A minor*, and a small warm/cool **Mood** bar. A row of lights shows each kick, snare, hi-hat, break and drop, **Bar** counts the beats to three or four, and the text also names the bass note and the chord, such as *Am* for A minor.
- **Style settings** appear only when used: Wave has its start, speed and beat interval; Ripple has its start, speed and tail; Trail has which sound to follow, its start and speed; Sparkle has lights per hit; Spectrum has its band count. **Hit strength**, under **Detect**, is for Sparkle, Drums and **My rules**. Higher Hit strength means fewer bass, middle and high hits. The three small lights beside those meter levels blink when a hit is detected. Trail smooths sound over 0.4 seconds. The lights calm down in silence.
- **Sensitivity** is for the microphone: it sets how much louder than the background noise music has to be. It is disabled while listening to this computer. **Strength** sets how much the lights dim away from the active part.
- **Drums and hits** under **Detect** turns kick, snare and hi-hat on or off, each with its own strength. **Shortest time between hits** (50 to 1000 ms, 150 by default) is for drums and hits. The app tells drums apart by where their sound grows, so a clap can pass for a snare, and a hi-hat together with a snare is often missed.
- **Notes and key** chooses which of the 12 notes count and how clear a note must be, and shows how strongly each one sounds. The key can be found or set, and **Ignore notes outside the key** leaves the others out. The app can mix up related keys, such as C major and A minor.
- **Parts of a song** has one sensitivity for the build-up (the music keeps rising for some seconds), the break (the bass goes away) and the drop (the bass comes back after at least 3 seconds). **Bar start** needs a steady tempo. Without clear signs, such as chord changes, it can pick another beat than the first, which **This is beat 1** corrects.
- **Detect** starts with what most songs need. **Music type** sets the strengths and sensitivities for *Dance*, *Rock*, *Calm* or *Voice and guitar*, and keeps your notes, key, tempo, bar and range. **Reacts to** then moves all strengths together, from only strong sounds to soft ones too. For beats, the left end flashes only on the strong ones, such as every second beat, once the app has found where they repeat, and the right end adds soft ones where no strong one is heard. In a steady song with clear beats the right end changes little, as every beat already flashes. The slider is hidden while the lights use none of this, as with Level or Flow. **Reset** brings everything in Detect back to how it was at first.
- **Fine-tune** has the rest in five groups: beats and tempo, drums and hits, your range, notes and key, and song parts and loudness. A closed group says what it is set to, *Used now* marks those that change the lights with the chosen style or rules, and a dot marks those that you changed. One group is open at a time, is remembered, and has its own reset. The graph shows the sound of the open group. A small light beside a setting flashes when its sound is heard.
- **Tempo** corrects a wrong count: *Half* leaves out every other beat, *Double* counts twice as fast, and **Tap the beat**, pressed in time 4 times or more, sets the tempo until you choose something else. The app still has to hear beats, which it places in that tempo. **Bar** has 3 or 4 beats, and **This is beat 1** starts the count where you press it, until the tempo is lost.
- **My range** is a part of the sound that you pick from 20 Hz to 16 kHz, with its own strength. Rules use its level or its hits when they choose *As in Detect*. Its strength counts for the hits of every range. A loud snare can still set off a deep range, which a higher strength prevents.
- **Quiet and loud**, under **React**, works with every pattern. **Dark when quiet, white when loud** makes the strip fully dark below one loudness and white above another, with your colors between. A bar shows how loud it is now. Set **White above** yourself, also higher than the song ever gets or at *Never white*, or play something loud and press **This is the loudest**. These levels are not compared with the song, so changing the volume of the music can need new ones.
- **Loudness:** **Go dark when the music stops**, under **React**, turns the lights off after a silence of 0.2 to 3 seconds and on again at the first sound. A *Sudden loud moment* is a jump in volume compared with the 2 seconds before, and *Energy* tells how lively the last seconds are compared with the last minutes. **Light each side**, also under **React**, adds two rules, so that the left and the right of the sound fill their own half of the strip. The pattern you picked becomes My rules and goes on, unless you already have rules there, which then play instead. Click it again to take the two rules away. It works for the sound of this computer, and shows little for songs that are the same on both sides.
- **Detect** shows and tunes the beats. It has a graph, with the listening state above it, which stays empty until music starts and then draws the last 6 seconds: the strength of each hit of the chosen sound (beats, kick, snare, hi-hat, bass, middle or high hits, or your range) as a filled curve on a logarithmic scale from 0.5 to 16 times the recent average, with a mark on every beat. **Find beats in the drums only** uses the percussive part of the sound for beats and hits, so steady notes are less likely to be heard as drums; it works with Automatic and My line. **Beats** is *Automatic* or *My line*. Automatic shows the moving required strength as a dashed line. My line shows a solid, level line that you can drag up or down with the mouse or a finger near the line; dragging from Automatic switches to My line at the value where it was dropped. The line is also a slider for the keyboard and screen readers, and shows its value such as `2.4x`. With My line, **Listen for** chooses *All*, *Bass*, *Middle* or *High* sounds, and **Shortest gap** sets 400 to 2000 milliseconds between beats. A set line hears only hits above it and never predicts beats, so the lights can follow slightly later; the tempo shown still comes from all sounds. The separate bass, middle and high hit lights are not changed by My line. Wave and Ripple use the same heard and predicted pulses as Pulse. Beat rules in **My rules** use the same pulses, so Automatic and My line work there too; hit rules use the bass, middle and high hits with the same **Hit strength**. The main settings have one **Sharp ↔ Smooth** slider (0 sharp to 100 smooth) where it has an effect: for Pulse, Sparkle and Drums, and for *Next color on the beat* in any style except Wave; Flash, Sparkle and Next color rules have the same slider in their Settings. The timing is limited by the time between flashes, also when flashing every 2 or 4 beats: at full strength the light falls to half or less between flashes and peaks within one frame of the beat. Fully smooth fades as slowly as the time between flashes and the limit of 3 flashes per second allow. A look or rule without the new value shows *Older timing* until you move the slider. It keeps its old Hold and Fade, shortened only if the light would not fall to half; an old Rise is left out, because the light must peak on the beat. Switching from Pulse to **My rules** keeps the timing, including Pulse's own fade when no timing was chosen. With Pulse, **Flash every**, under **React**, chooses every 1, 2 or 4 beats; a skipped beat does not cut off the last fade. Other styles ignore Flash every N beats. The line can be set before Start, on the empty graph. For the microphone, Sensitivity also decides whether music is heard. Changing the sound source or stopping clears the graph.

The volume is smoothed first and then stretched between the recent quiet and loud moments, using at least 30% of the highest value as the range, so **Level** and **Flow** use most of their range on both quiet and loud songs without making a steady sound jump.

**Music looks** in the Gallery start the music with one click, or change it while it plays: *Disco Beat*, *Dance Floor*, *Rock Concert*, *Equalizer*, *Smooth Jazz*, *Slow Song*, *Color Wave*, *Ripples*, *Sound Trail*, *Sparkles*, *Drum Kit*, *Club*, *Concert* and *Follow the Song*. **Follow the Song** is *Colors that follow the song* in orange, red and green. **Equalizer** uses 16 bands; an older saved Spectrum look keeps 3. **Club** flashes the middle on bass hits, sparkles white on high hits and sends a color wave from the center every 4 beats. **Concert** fills from the center with the volume, sends a ripple on each beat and follows the tone with the colors. Both use Vivid colors, sensitivity 0.6 and strength 0.8. A look with rules shows **My rules** as its style, and the panel calls it *Your own rules (N)*. **Edit** opens a look in the Music tool. **Save as a music look** in the Studio keeps the style, colors, color change, sensitivity, strength, style settings, rules, **White flash on beats**, everything under **Fine-tune**, the **Sharp ↔ Smooth** value, and the beat and flash settings, including **Find beats in the drums only**, under a name. New remembered choices start Spectrum at 16 bands; older saved looks without that setting keep 3. A look does not keep what the app listens to: it uses what you last chose under **Listen to**, and the Gallery says which that is. Saved looks are in `data/music_looks.json` in the app data folder. If you delete a saved scene whose colors a look uses, the look falls back to the colors of Disco. Older saved looks load without rules, with the color change turned off and automatic beats and flashes; a look without **Sharp ↔ Smooth** keeps its old flash timing and its rules keep their old fade, settings they did not have use the defaults in the table (centre, 25 segments/s, 12-segment tail, volume, 4 lights, hit strength 3.0 and 3 bands). Switching to **Surprise me** turns rules off and picks a style.

Style, colors, color change, rules, sliders, beat line and flash settings can change while the music plays, and the app remembers them. With Automatic and a steady tempo the app predicts the next beat and sends it early by the light delay, otherwise it follows the beats as they come. Up to 160 BPM every beat pulses, faster songs pulse on every second beat, as the L930 takes about 7 to 8 changes per second. A heard flash or hit that cannot be shown from its start still appears at full strength in the first frame that can show it. In silence, before any sound is heard, or when the sound cannot be opened, the strip settles into a calm, dim version of the colors; with the microphone, mere noise does too.

The app listens only between Start and Stop, shows *Listening* or *Microphone on* in the title bar meanwhile, and never stores or sends the sound. The music keeps playing while the window is hidden.

**Setup** under **Listen** has the **light delay**: it plays a click every 2 seconds and flashes the strip gently. Move the slider until both come together. The delay is kept for each strip.

While the music plays, the app sends only the newest frame, never more than one at a time, and limits large brightness changes on a quarter of the strip or more to 3 flashes per second. The music status reports how many of the last 5 seconds of frames the limiter calmed; when it is more than 10%, **My rules** says under the rules: *The strip calms some flashes. Fewer or slower rules look smoother.* Stop, quitting from the tray and signing out bring back what the strip showed before. Painting, a color, a scene, the power or the tray stops the music instead, and the brightness slider dims it. If the strip cannot be reached for 30 seconds, the music stops and says so.

### Ever-changing Scenes and Scenes Over Time

The **Ever-changing** group of the Gallery has scenes that the app works out itself, 4 times per second: **Waves**, **Twinkle**, **Candle**, **Lava Lamp**, **Aurora** and **Rain**. **Adjust** in the panel lets you pick their colors from a few other scenes, and the app remembers your choice. The L930 jumps from one frame to the next instead of fading, so the scenes move slowly and change each segment only a little per frame, and they keep within the same flash limit as the music.

The **Over time** group has scenes that the app changes every few seconds or minutes, while the strip runs each step's own motion in between. **Sunrise** goes from dim deep red to bright warm white, and **Sunset** the other way, over 10, 20 or 30 minutes in steps of 10 seconds that are too small to notice, and then stay. Sunset can turn the strip off at the end. **Drift** moves to a neighboring palette every 2 minutes, with a slow breathe, and goes around again.

Only one thing plays on a strip at a time: an ever-changing or over-time scene replaces music, a show or another scene, and the other way round. Painting, a color, a scene, the power or the tray stops it, and the brightness slider dims it while it runs. **Stop**, closing the window to the tray and quitting stop it too, and the strip keeps the last frame as a still design that you can paint. Minimizing the window keeps it running.

**Save** in the panel keeps a running ever-changing or over-time scene with its settings, and a surprise as it was made, also while it runs, so that it starts the same way again. Otherwise it keeps what the strip shows. Saved scenes are kept in `data/scenes.json` in the app data folder. Since this version the file also has the kind of each scene; a file from an earlier version is read as it is and written in the new form at the next change.

### Light Shows

**Show** in the **Studio** plays a song with lights timed to it.

**Open a song** takes an MP3, OGG, FLAC or WAV file and designs a show for it. The app first studies the whole song in the background, with its progress and a **Cancel** button: the beats and tempo, the strong moments such as a drop, the quieter and louder sections, and each section's notes, key and mood. **Show colors** chooses the colors: **My colors** uses your own palette on the full spectrum (change, add or remove each color, up to 8) and uses only those colors; **Random** lets the app pick colors for each section from the six color sets by its mood (the three warmest sets for major sections, the three coolest for minor ones, and all six otherwise); or pick one preset such as Disco, Vivid or Neon. Two separate buttons, off by default, add a white flash on strong moments and move each beat's color halfway towards the note's light color; with both off, every moment stays within the selected colors. The show changes its colors and character between sections, lights similar sections in a similar way, and builds up before strong moments with faster, brighter flashes. The same song always gets the same show. **Surprise me** designs another one with the chosen colors and buttons, which takes over at once, also while the song plays. A Beat Saber map keeps its own colors, and an already open show changes when you press **Surprise me**.

**Open a Beat Saber map** opens a map, a `.zip` file that you downloaded yourself from [BeatSaver](https://beatsaver.com). The app does not download, include or share maps.

- Maps of format versions 2, 3 and 4 work, including tempo changes. The app uses the difficulty with the most light events.
- The map's five light groups each light a fifth of the strip: left, rings, center, back and right. On, flash, fade and blend events show in the map's own colors and color boost, or in red and blue for a map without any. Other effects are left out.
- The strip takes about 7 to 8 changes per second, so events that follow closer on one part of the strip are combined, keeping the strongest ones on the beat.
- **Play**, **Pause**, **Stop**, the position slider and the volume control the song. The lights follow the position that you hear, sent early by the light delay, also after pausing and moving in the song. At the end of the song and on Stop, the strip shows what it showed before.

Maps are read as untrusted files: the app limits their size and number of files, reads them in memory without unpacking anything to the disk, and says what is wrong with a damaged map. For a map without light events that the strip can show, the app offers an automatic show for its song instead.

### Editing and Saving Shows

Below the player, the **editor** shows the song's waveform, its beats and every moment of the open show on a timeline. It always works on a copy: the map, the song or the saved show that it came from stays as it is. Before anything replaces a show with changes that you have not saved, such as another song, a saved show or **Surprise me**, the app asks whether to overwrite them.

- Click the track to add a moment with the settings of **New moments**. Drag a moment, or use the arrow keys on it, to move it. Select it to change its time, part of the strip, action, color, strength and priority, or delete it with the Delete key.
- **Snap to beats** places moments on the nearest beat. **Zoom** in and out with the + and − buttons. **Undo** and **Redo** take back changes, also with Ctrl+Z and Ctrl+Shift+Z.
- Click the time line above the track to play from there. Changes take effect on the strip at once, also while the song plays.
- **Tap along**: while the song plays, press T for the whole strip or 1 to 5 for a fifth of it. Each press adds a moment on the nearest beat.
- **Add notes from a MIDI file**: choose which track lights which part of the strip, with higher notes further along it, and shift the notes in time until they match the recording.

**Save as a new show** keeps the open show under a name, and **Saved shows** in the Gallery lists them. They are in `data/shows.json` in the app data folder. It stores where the song is, not a copy of it, and asks for the song if it has moved. Shows can be opened, renamed and deleted. Saving writes a new file next to the old one and then replaces it, so a crash cannot damage the saved shows, and a file that cannot be read is never overwritten.

### Quick Tips

- **System tray**: Close the window to minimize to tray. Right-click the tray icon for quick power and brightness controls.
- **Multiple devices**: Add more devices from the device list. The app remembers all of them.

## Tech Stack

| Layer    | Technology |
|----------|------------|
| Frontend | React 19, TypeScript, Tailwind CSS, Vite |
| Desktop  | Tauri v2 |
| Backend  | Rust (tokio, serde, keyring, cpal, rustfft, rodio, zip, midly) |
| Device API | [tapo](https://github.com/mihai-dinculescu/tapo) crate |
| Icons    | Lucide React |

## Development

After cloning, turn on the pre-commit hook. It refuses logs, archives, audio, large files and MAC addresses:

```bash
git config core.hooksPath .githooks
```

Keep local test files, such as Beat Saber maps, songs and logs, in `local-test-files/`. Git ignores that folder.

### Architecture

```
tapo-controller/
├── src/                   # React frontend (TypeScript)
│   ├── App.tsx            # Main application component
│   ├── segmentAnimation.ts # Estimated motion of custom effects
│   ├── stripChanges.ts    # Sends changes to a strip one at a time
│   ├── stripReading.ts    # The one reader of what is on a strip
│   ├── music/             # Music and Show tools, show editor, saved shows, sound meter, light delay and live output
│   ├── components/        # UI components (DeviceView, NowPanel, Gallery, Studio)
│   └── styles/            # Tailwind CSS styles
├── src-tauri/             # Tauri + Rust backend
│   ├── src/
│   │   ├── lib.rs         # App setup, tray, reconnect timer
│   │   ├── commands.rs    # Tauri command handlers (IPC API)
│   │   ├── device.rs      # Tapo device abstraction (L900/L920/L930)
│   │   ├── virtual_strip.rs # The pretend L930 and its window
│   │   ├── session.rs     # Renews expired sessions, stops after a refused login
│   │   ├── logging.rs     # Log history: privacy, repeated-message folding, detailed logging, the plugin setup
│   │   ├── log_commands.rs # The commands behind the Logs screen
│   │   ├── scenes.rs      # Lists and starts the built-in scenes
│   │   ├── segments.rs    # Converts segment data, paints and moves segments
│   │   ├── strip_looks.rs # Describes whatever is on the strip
│   │   ├── live_scenes/   # Live scenes drawn by the app, through the frame output of music/
│   │   ├── evolving_scenes/ # Evolving scenes: steps, timing and sending them
│   │   ├── music/         # Sound input and analysis, beats, styles, fast frame output, flash limit, restoring the lights
│   │   ├── show/          # Light shows, Beat Saber maps, automatic shows, saved shows, MIDI notes and playing
│   │   ├── storage.rs     # JSON persistence (devices, settings, paths for saved scenes, looks and shows)
│   │   ├── discovery.rs   # Local network device scanning
│   │   └── credentials.rs # Login in memory, OS keychain integration
│   ├── vendor/            # Patched tapo crate, see its README
│   ├── scripts/run-dev-macos.sh # macOS dev runner: bundles, signs and launches the app
│   ├── .cargo/config.toml # macOS Cargo runner hook for `npm run dev` and tests
│   ├── tauri.conf.json    # Tauri app configuration
│   ├── tauri.macos.conf.json # macOS-only window chrome (native title bar, full screen)
│   └── Entitlements.plist # Release audio-input entitlement (hardened runtime)
├── docs/                  # Screenshots
└── package.json           # Frontend dependencies & scripts
```

### Scripts

```bash
npm run dev          # Start Tauri dev mode (Vite + Rust with hot reload)
npm run build        # Build release binary for current platform
npm run dev:vite     # Start only the Vite frontend dev server
npm run build:frontend  # Build only the frontend
npm run setup:mac-signing  # macOS: create the local signing certificate explicitly (normally automatic)
```

## Credits

- [tapo](https://github.com/mihai-dinculescu/tapo) - Unofficial TP-Link Tapo API client for Rust
- [react-colorful](https://github.com/omgovich/react-colorful) - Lightweight color picker component
- [Tauri](https://v2.tauri.app/) - Desktop application framework

## License

MIT License - see [LICENSE](LICENSE) for details.
