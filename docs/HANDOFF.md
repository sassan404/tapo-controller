# Handoff

Where the work stands, for whoever continues it. Updated on 2026-12-21 after music step 3 of 4.
Rules for working in this repository are in [`AGENTS.md`](../AGENTS.md). What the app does, and where the code is, are in
[`README.md`](../README.md). This file only has what those two don't.

Update or delete this file when it no longer matches the code. The code is right, not this file.

## Start here

1. Read `AGENTS.md`, this file and the README sections on the area you change.
2. Run `git status -sb` and inspect the recent changes before starting.
3. Check that everything passes before you change anything:

   ```bash
   flatpak-spawn --host --directory="$PWD" cargo check --manifest-path src-tauri/Cargo.toml
   flatpak-spawn --host --directory="$PWD" cargo test --manifest-path src-tauri/Cargo.toml
   node node_modules/typescript/bin/tsc --noEmit
   npm run build:frontend
   ```

   All four checks pass. There are no frontend tests.

## State

- Music steps 1 and 2 provide color reactions, live volume/tone scaling, separate Automatic and My
  line beat controls, predicted beats, and configurable Pulse flashes. The user tried the step 2
  checklist on the real strip and reported: **all fine**.
- Music step 3 adds independent bass/middle/high hits and a live-only 16-band analyzer, plus Wave,
  Ripple, Trail, Sparkle and Drums. Spectrum can use 3, 8 or 16 bands. New settings are saved with
  music looks and remembered choices; old looks without a band count stay at 3. Five built-in looks
  were added and Equalizer now uses 16 bands. The flash limiter remains last and unchanged.
- Step 3 has not been tried on the real strip yet. Step 4, the rule editor, is not built.

## Next steps

In this order, unless the user says otherwise:

1. **Have the user try music step 3 on the strip** with the checklist below, and fix what fails.
2. **Review the Gallery changes:** `look_history.rs`, `surprise_generator.rs`, `music/color_sets.rs`,
   `GallerySurprise.tsx`, `LookCard.tsx` and `Gallery.tsx`.
3. **Ask about schedules.** 13 commands have no caller in the interface: `last_ip`, `device_info`,
   `device_effect`, `available_effects`, `list_presets`, `create_preset`, `delete_preset_cmd`,
   `apply_preset`, `list_schedules`, `create_schedule`, `update_schedule`, `delete_schedule_cmd` and
   `toggle_schedule`. The README still lists schedules and presets as features.
   The proposal was to build a schedules screen that starts scenes, such as Sunrise at 7:00, and to
   remove the old single-colour presets. The user hasn't decided.
4. **A real build:** `npm run build` has not been tried recently, and there is no installed app yet.
   The AppImage step may need extra packages.
5. **The screenshot** in `docs/` shows the old layout.

### Music step 3 checklist for the real strip

- [ ] Color Wave with a clear beat: each beat sends a new colour out from the centre.
- [ ] Change its speed and starting point while it plays: the waves follow.
- [ ] Ripples: smooth rings without stutter.
- [ ] Sound Trail: loud moments travel along the strip.
- [ ] Sparkles with cymbals or hi-hats: small lights flash and fade.
- [ ] Drum Kit: bass in the middle, bright sounds at the ends.
- [ ] Spectrum with 3, then 16 bands: 16 shows much more detail.
- [ ] Pause the song in each new style: the lights calm down.
- [ ] An older saved look still looks as before.

Ideas for later, none agreed: moods as a Gallery filter, colour cycles, following a prepared song that
plays elsewhere, several strips at once, finding a strip whose IP address changed, and offering the
`tapo` patches to its author.

### Still to try on the real strip

Music steps 1 and 2 have been tried and reported as all fine. Step 3 still needs the checklist above.
These other behaviors are not confirmed:

- [ ] A Beat Saber map, an automatic show, and playing a saved show from the Gallery
- [ ] Unplugging the strip: the panel and the log say so once, and it recovers by itself
- [ ] Gallery: each filter, search by colour, Edit, Use with music, and Surprise me with each filter
- [ ] Back to the previous look, over several kinds of looks
- [ ] The panel in all three layouts: side by side, on top, and one line
- [ ] Detailed logging for some minutes: private values are always `[hidden]`
- [ ] Leaving the app open overnight, then painting: the session is renewed

## Working with the user

- They are not a Rust developer. Explain in plain words, say what to test, and give exact commands.
- They like a plan and a recommendation first, small steps, and a checklist for the strip after each.
- They run the app and test the strip themselves. You run the checks.
- They usually take over a prompt into a new session. Such prompts need the goal, scope, limits, tests
  and a "done when" list, and must work without this conversation.
- Ask when a requirement is unclear, instead of picking a default.
- Never say something works on the strip unless the user or the log says so.

## Facts about the strip

An L930 with 50 segments on firmware 1.4.3. L900 and L920 are untested.

- **Segment rules:** `segments` lists the last position of each colour band, counting from 0. `states`
  has one `[hue, saturation, brightness, 0]` per band. Off is `[0, 0, 0, 0]`. The rule's own `brightness`
  scales every state.
- **Never send displayed colours back.** They are already scaled, so the strip would get dimmer with
  every change. Start from the unscaled design.
- At most 4 `display_colors`, or the strip rejects the rule.
- A **fixed effect ID** updates in place without a blink. The app's IDs start with `TapoController_`.
- Types: `none`, `flicker`, `breathe`, `circulating`, `chasing`, `bloom`, `stacking`, with a speed from
  1 to 10. Without a speed nothing moves. `carousel: 1` means the whole strip takes the colours in turn.
- The strip reports an animation's settings, never its current frame. The previews are estimates.
- It takes about **7 to 8 changes per second**, and jumps between frames instead of fading.
- It can report a leftover `lighting_effect` without a brightness, or with garbage in it. The vendored
  crate skips those, as they made every read fail before.
- **It locks itself after too many failed logins.** Log in again only for an expired session, and
  never repeat a refused login automatically. See `session.rs`.
- Unknown: whether every change is written to its permanent memory. So keep the rate modest.

## Decisions to keep

- **One reader, one writer.** `stripReading.ts` is the only reader, and `stripChanges.ts` sends one change
  at a time. In Rust, a change holds the change lock from its first read to its last write.
- **`src-tauri/vendor/tapo` is a patched copy of `tapo` 0.13.0,** as the published crate cannot read
  segments, dim an effect or send a speed. Every patch is listed in `src-tauri/vendor/README.md`.
- **The password** is only in memory and, with "Remember me", in the system keychain. It never goes to a
  file, a log or the interface.
- **The microphone never starts by itself.** A music look does not say what to listen to, and Surprise me
  never changes it.
- **At most 3 large flashes per second,** applied to the final frames in `music/flash_limit.rs`.
- **Music colour reactions** apply to the palette before the style renders it, in
  `music/color_reaction.rs`. Beat colour steps use the visible pulses counted once in
  `beat_clock.rs`, never going back across prediction switches. Dark segments stay dark. Vivid and
  Neon are music colour sets only, not scenes; `color_sets()` stays the six old scenes for
  automatic shows.
- **What stops when:** ever-changing and over-time scenes stop when the window closes, and the strip keeps
  the last frame. Music and shows go on in the tray, and stopping them brings the earlier lights back.
- **Words in the interface:** Still, Moving, Ever-changing, Over time. In code and files they are
  strip, live and evolving.
- **Saved files** carry a version. A file that exists but can't be read is never overwritten.
- **Logs** pass through `hide_private` in `FilteringLogger` before any target. Don't skip a message inside a
  `fern` formatter: `fern` then writes the original, with its private values.
- **Beat Saber maps** are opened by the user, never downloaded or included, as they contain copyrighted
  songs. Treat them as untrusted input.

## Good to know

- **Log files:** `~/.local/share/com.bartag.tapo-controller/logs/`. Start there for any failure.
- **"The app won't open"** is often an old copy: closing the window only hides it in the tray, and a second
  `npm run dev` fails while port 5173 is taken.
- **"Command … not found"** in the log came from an old Rust build with a newer interface while developing.
  Restarting the app fixes it.
- **Test maps and recorded replies** are in `local-test-files/`, which Git ignores. Don't quote private
  values from there.
- **History was rewritten on 2026-12-19** to remove two maps with songs and a log with private data that had
  been pushed. GitHub can still show the old commits to someone who has their IDs. Whether the user asked
  GitHub to remove them is not known.
- **`flatpak-spawn --host` can run anything on the user's computer.** Use it only for `cargo` in this project,
  and ask before anything else.
