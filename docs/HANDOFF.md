# Handoff

Where the work stands, for whoever continues it. Written on 2026-12-21 after commit `c7aa199`,
with step 2 of the music improvements uncommitted on top. Rules for working in this repository are
in [`AGENTS.md`](../AGENTS.md). What the app does, and where the code is, are in
[`README.md`](../README.md). This file only has what those two don't.

Update or delete this file when it no longer matches the code. The code is right, not this file.

## Start here

1. Read `AGENTS.md`, this file and the README sections on the area you change.
2. Run `git status -sb` and `git log --oneline -5`. If there are commits after `1f9ba0a`, parts of
   this file may be done already.
3. Check that everything passes before you change anything:

   ```bash
   flatpak-spawn --host --directory="$PWD" cargo check --manifest-path src-tauri/Cargo.toml
   flatpak-spawn --host --directory="$PWD" cargo test --manifest-path src-tauri/Cargo.toml
   node node_modules/typescript/bin/tsc --noEmit
   npm run build:frontend
   ```

   With step 2 uncommitted all of these pass, with 335 Rust tests. There are no frontend tests.

## State

- Branch `master`, 7 commits ahead of `origin/master`. Nothing is pushed since `e2adce8`.
- All planned steps are committed: painting, motions, scenes, music, light shows, logs, the panel,
  and the Gallery and Studio.
- The last two commits, `bab9fe7` (logs) and `1f9ba0a` (Gallery filters, search, card menus, Back),
  passed the checks above, but **nobody has reviewed `1f9ba0a` in full** and the user hasn't reported
  trying it.
- **Committed `c7aa199`: step 1 of 4 music improvements.** Colour reactions (`off`,
  `next_color_on_beat`, `follow_tone`, `follow_loudness`, with beats per colour and amount) in
  `music/color_reaction.rs`, applied before all styles; beat pulse counting in `beat_clock.rs`;
  stretched live volume and tone in `sound_analysis.rs`; `This computer` ignores the noise check
  and tolerates about 0.5 s of silence, while `Room` keeps both; Vivid and Neon colour sets for
  music only (automatic shows still use the old six); new UI in `MusicTab.tsx`; built-in looks
  updated. The user tried step 1 on the real strip and reported: **all fine**.
- **Uncommitted: step 2 of 4 music improvements.** Heard flashes now start at full strength in
  the first frame that can show them at any light delay, including 500 ms, and still count once
  when switching between heard and predicted beats in `beat_clock.rs`. Volume is smoothed before
  being stretched with a minimum 30% range measured from the highest value in
  `sound_analysis.rs`; `LiveSound::default()` is silent, so the lights stay calm before any sound
  and when the input cannot be opened. `MusicSettings` and `musicChoices.ts` gained `beat_line`,
  `flash_shape` and `beats_per_flash`, kept in built-in and saved looks and remembered choices,
  with old looks loading as automatic/null/null/1. My line detection, per-range growth history
  for all/bass/middle/high and the shared `SoundInput` beat line live in `beat_detection.rs`,
  `sound_analysis.rs`, `sound_input.rs` and `music_commands.rs`; predicted beats stay automatic
  only. Pulse can flash every 1, 2 or 4 beats and use a rise/hold/fade shape with overlapping
  flashes taking the brighter one, while colours change with pulses; other styles ignore those
  settings. Live graph steps are buffered beside `LiveSound` and sent every 50 ms with the step
  length; the new `src/music/BeatGraph.tsx` and the closed "Advanced: beats and flashes" section
  in `MusicTab.tsx` draw the last 6 seconds, show the automatic dashed line or a draggable solid My
  line with keyboard/slider support, and remember every setting through looks and Surprise me.
  All four checks pass with 335 Rust tests. Steps 3 and 4 (16 bands, ripples and other effects, a
  rule editor) are **not** built.
- Step 2 has not been tried on the real strip yet.

## Next steps

In this order, unless the user says otherwise:

1. **Have the user try step 2 on the strip**: Automatic with Pulse as before; a song without a
   steady beat brighter than before; drag the line up/down; Listen for Bass then High; flash
   every 2 beats with a long fade; quiet and loud songs both move; save a look with My line and
   start it again; switch This computer -> Room -> This computer and keep the line. Fix what
   fails, then commit step 2 by name.
2. **Have the user try what is untested** (list below), and fix what fails.
3. **Review `1f9ba0a`:** `look_history.rs`, `surprise_generator.rs`, `music/color_sets.rs`,
   `GallerySurprise.tsx`, `LookCard.tsx` and `Gallery.tsx`.
4. **Ask about schedules.** 13 commands have no caller in the interface: `last_ip`, `device_info`,
   `device_effect`, `available_effects`, `list_presets`, `create_preset`, `delete_preset_cmd`,
   `apply_preset`, `list_schedules`, `create_schedule`, `update_schedule`, `delete_schedule_cmd` and
   `toggle_schedule`. The README still lists schedules and presets as features.
   The proposal was to build a schedules screen that starts scenes, such as Sunrise at 7:00, and to
   remove the old single-colour presets. The user hasn't decided.
5. **A real build:** `npm run build` has not been tried recently, and there is no installed app yet.
   The AppImage step may need extra packages.
6. **The screenshot** in `docs/` shows the old layout.

Ideas for later, none agreed: moods as a Gallery filter, colour cycles, following a prepared song that
plays elsewhere, several strips at once, finding a strip whose IP address changed, and offering the
`tapo` patches to its author.

### Not tried on the real strip, as far as we know

The app's log up to 2026-12-21 21:39 shows only Sunrise, Sunset, Twinkle, Waves, Candle and Aurora
starting. It shows no music, no show and no lost strip. So these need a try:

- [ ] Music from this computer and from the microphone, with each style, and a music look,
      including the colour change options, Vivid/Neon sets, the live graph and My line, Flash
      every 2 or 4 beats and custom flash shapes (step 2 is untested on the strip)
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
