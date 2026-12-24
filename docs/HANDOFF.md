# Handoff

Where the work stands, for whoever continues it. Updated on 2026-12-24 after ordering React in steps, with previews of the patterns.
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

   All four checks pass with no warnings, and there are 480 Rust tests. There are no frontend tests.
   A lower test count only follows removed tests.

## State

- Music steps 1 and 2 provide color reactions, live volume/tone scaling, separate Automatic and My
  line beat controls, predicted beats, and configurable Pulse flashes. The user tried the step 2
  checklist on the real strip and reported: **all fine**.
- Music step 3 adds independent bass/middle/high hits and a live-only 16-band analyzer, plus Wave,
  Ripple, Trail, Sparkle and Drums. Spectrum can use 3, 8 or 16 bands. New settings are saved with
  music looks and remembered choices; old looks without a band count stay at 3. Five built-in looks
  were added and Equalizer now uses 16 bands. The flash limiter remains last and unchanged.
- Music step 4 adds **My rules**, up to 8 rules that read as one sentence: when a sound plays, show
  an effect on part of the strip with its own settings. It adds the rule model and correction in
  `music/music_rules.rs`, shared effect functions and rule rendering in `music/music_styles.rs`,
  `rules_from_style`, the `test_light_rule` and `rules_from_style` commands, the flash limiter's
  held back share in the music status, the rule editor in `src/music/RuleEditor.tsx`, and the
  built-in Club and Concert looks. Old looks load without rules, and a look with rules shows
  **My rules** and *Your own rules (N)*. The nine styles, beat detection, My line, hits, bands and
  the flash limiter behave as before.
- Music step 4 was tried on the real strip and reported: **all fine**.
- Music step 5 is added in code and tests, **not yet tried on the real strip**. It adds:
  note/chroma analysis, key and mood (Krumhansl-Schmuckler), and the drum/melody split (HPSS) in
  `music/note_analysis.rs` and `music/sound_analysis.rs`; the three new color changes *Notes as
  light*, *Notes from my colours* and *Follow mood*; the rule sounds *Note*, *Drums* and *Melody*
  and rule color *Colour of the note*; the *Find beats in the drums only* switch (shared with the
  audio callback without reopening the stream, saved with looks, off for old looks); the note,
  key, mood and drum/melody levels in the live sound meter; and automatic shows choosing warm or
  cool six-set palettes by each section's mood and tinting beats halfway to the beat note. A
  song's sections and beats are analyzed with the same chroma analyzer. *Follow mood* has no
  rule equivalent: switching to **My rules** says *Follow mood is not carried over to rules*.
  `Show.colors` now holds the used set colors and note-tinted colors (the saved-show color limit
  was raised from 32 to 512).
- **Music step 6** replaces the Music **Colors** picker with individual colors chosen from the
  full HSV spectrum: **My colors** (edit, add up to 8, remove) and **Random** (a fresh harmonious
  palette each start, or when Random is picked again while playing), with the old scene, Vivid, Neon,
  saved-scene and *On the strip now* choices kept in an **Or use a preset** dropdown. The Music tab
  also has **Extras** buttons: **Only my colors** (on by default, overriding the others so live
  music only changes color placement and brightness), **White flash on beats** and **Tint beats to
  the note**. With **Only my colors** on, live music stays inside the selected palette: *Notes as
  light* and *Follow mood* pick selected colors only, and rule colors *White* and *Colour of the
  note* wait for the matching button. Older saved music looks without the new switches load with
  them on and **Only my colors** off. Saved music looks keep their `custom_colors`. The Show tool has its own **Show colors** section (separate from
  Music) with the same custom palette, Random (the existing mood-based section sets) and a preset
  dropdown, plus separate **White flash on strong moments** and **Tint beats to the note** buttons,
  both off by default. With both off, an automatic show uses only the selected palette. Custom and
  Random live palettes are resolved in `color_sets.rs`; show design options live in
  `show/automatic_show.rs` and are sent with `open_song`, `design_show_for_map` and `next_variation`.
  Music and Show choices each have their own localStorage entry. Not yet tried on the real strip.
- **Music step 7** fixes five problems, all in code and tests, **not yet tried on the real strip**:
  Next color rules for bass, middle, high and beat keep monotonic per-session counts (including the
  Test button) so breaks do not jump colors back; White and Colour of the note rules work with
  **Only my colors** off without Extras, and are disabled with an explanation and turn-off button
  while it is on; a new optional **Sharp ↔ Smooth** value (0–100) drives Pulse, Sparkle, Drums,
  Flash/Sparkle/Next-color rules and Next-color-on-beat, limited by the time between flashes so it
  falls to half or less and peaks within one frame, while old looks keep their Hold/Fade or old
  fade with the same limit (an old Rise is left out); switching to **My rules** carries the smoothness, old shape or automatic fade over; and
  next-color changes blend with `color_mixing::mix` when **Only my colors** is off, or spread from
  the center within the palette when it is on, finishing before the next change. Old rules without
  the new values keep working.
- **Step 8** adds the **Play** tool and gives Music the same three things, all in code and tests, **not yet
  tried on the real strip**. `music/light_touch.rs` has what both share: `ColorEcho`, `LightNotes` (colors played
  by hand) and `vibrate` (Tremble and Vividness). `play/play_source.rs` has Hold, Blink and Blend, one color or
  side by side, 6 to 150 colors a minute. `play/play_commands.rs` has `start_play`, `update_play`, `press_light`
  and `release_light`; the last two go to Play or Music, whichever runs on the strip, and `stop_music` stops both.
  Play uses the Music output kind, so it goes on in the tray and Stop brings the earlier lights back. Its settings
  are in localStorage (`play-choices`) and are not saved as looks. Music looks save `touch`; old looks load with
  echo and vibration off. **White flash on beats** and **Tint beats to the note** now work together with **Only my
  colors**.
- **Music tab regrouped** (interface only, no change to the lights or saved looks), **not yet tried in the app**.
  `MusicTab.tsx` keeps the choices and has one file per part: `ListenSection`, `DetectSection`, `ColorsSection`,
  `ReactSection`, then Play along. New detection options go in `DetectSection`. The full `SoundMeter` moved to
  `NowPanel`: always below the strip in the side layout, and behind **More** in the others.
- **Several color combinations** in Music, so that the lights can later switch between them (what triggers a switch is
  not decided or built). **Not yet tried in the app**. Each uses its own colors or ready-made ones (`source`, which is
  what the backend gets as `colors`). `music/colorCombinations.ts` has the list, `CombinationPicker.tsx` shows it. They are
  in localStorage (`music-choices`), and older choices are converted when they load. Each has an `id` that stays, for a
  later switch to refer to. The backend still gets only the chosen one, so switching while music plays will need the
  whole list there and in the looks. Looks, **Use with music** and **Surprise me** show one
  temporary combination (`is_temporary`, always the last) instead of changing one; a switch should leave it out. Show and
  Play keep their own palettes, with the same `ColorPaletteEditor` (whites, order, undo).
- **Colors that only the app knows** (Random, on the strip): `playing_music_colors` tells them, for the cards, the keys,
  the rules and **Keep these colors**. `distinctLitColors` in `paletteColors.ts` must count like `distinct_lit_colors`.
- **Every music change has all settings**, and a look waits for the strip first. `ChangeCount` in `music_commands.rs`
  drops one that comes after a newer change. Use `update_music` with `freshRandom` for new random colors.
- **Only my colors is always on** in Music, and its button is gone. The interface always sends `strict_colors: true`, also
  for old looks, and reads the rule color `note_light` as `own`. The backend can still mix colors, which nothing uses now.
- **Explanations behind a ?** in Music, the sound meter and the sliders shared with Play: `components/Hint.tsx` shows
  them, and all texts are in `music/musicHints.ts`. Change a text there when a setting changes. Put a `Hint` beside a
  label, never inside it. Paint and Show have none yet, and My rules only on **Sharp ↔ Smooth**. **Not yet tried in the app**.
- **Detect in a simple and a fine-tune part**, at the user's request, as one long list was overwhelming. Checked on the
  screens with pretend sound, **not yet tried in the app**:
  - `DetectSection.tsx` shows the music type, `ReactsToSlider.tsx` and the graph, then the groups of `detectGroups.ts`,
    closed. A new setting goes in a group, never in the simple part, and into its list of fields there, so that its
    reset and dot work. `isGroupUsed` must know every style and rule sound that uses the group.
  - **Reacts to** is not saved. It works out its place from the strengths, or from `beat_sensitivity` when the lights use
    only beats, and moves them all in proportion. It is hidden while the lights use nothing that it moves.
  - `beat_sensitivity` at 0.5 must find and predict beats exactly as before, as old looks load with it. Below it,
    `BeatDetector` compares whole hits, and `BeatClock::strong_prediction` predicts only every first, second or fourth
    beat if strong ones repeat there. Otherwise the lights follow each strong beat as it is heard. The tempo never changes.
    The limits (`AUTOMATIC_LINE`) were set with generated drums, so real songs may need others.
  - What changes the lights and not the detection is in React: **Go dark when the music stops** and `SideLights.tsx`.
- **React in steps**, at the user's request: pick a pattern (`STYLE_GROUPS`), adjust it, how the colors move
  (`COLOR_CHANGES`), then closed groups in `ReactFineTune.tsx`. Detect and React share `FineTuneGroup.tsx`.
  **Not yet tried in the app**. Names in older notes here: *Color change* is now **How the colors move**, *Extras* are gone,
  and **Tint beats to the note** is **Brighten the note's color** (Show keeps the old name, as it really tints there).
  - The backend still has all seven color reactions. `notes_as_light` is no longer offered, as it looked like
    `notes_from_colors`, but older looks keep it and show as **With the notes**.
  - A smooth sparkle no longer ends before the next hit (`sparkle_interval`), as fast hi-hats made Sharp and Smooth
    the same. Looks without the value keep the old fade. The flash limiter is unchanged and still last.
  - The cards show `previewLights.ts`, a simple copy of what `music_styles.rs` draws, with a made-up song. Change it when
    a style changes. It must not flash more than 3 times a second, and rests off screen or with reduced motion.
  - `kept_by_style` keeps the start, the speed and the beats per color of each style. Use `withStyle` to change the
    style. A new style needs an entry in `STYLE_GROUPS`, `STYLE_GOOD_FOR`, `STYLE_FIELDS` and maybe `NEEDED_SOUNDS`.
  - **Light each side** turns the pattern into My rules first, but never replaces rules that the user has.
- **My rules in plain sentences**, as "When Bands → Spectrum" confused the user. Interface only; the saved rules and what
  they do are unchanged. **Not yet tried in the app**. `ruleWords.ts` has the sentences and explanations, `RuleForm.tsx`
  the open rule, `RuleEditor.tsx` the list. A new rule sound needs a label and a group in `musicChoices.ts`, and a line
  in `RULE_SOUND_HELP` and in `MOMENTS`, `LEVELS` or `CHANGES`. Older notes here use the earlier names, such as *Bar start*
  (now **First beat of a bar**) and *Follow color* (**Move the colors**). Up and Down swap only rules that move colors.
  `ruleIdeas.ts` has what **Add rule** offers. `previewRule` in `previewLights.ts` draws one rule alone, with the same limits
  as the pattern cards, so change it when an effect changes.
- **Dark when quiet, white when loud** (`loudness_range.rs`, `LoudnessLimits.tsx`), at the user's request. **Not yet tried in
  the app**. `MusicSettings::loudness` is `None` for older looks, which then play as before. `LiveSound::loudness` is a fixed
  level from -60 dB (0) to 0 dB (1), unlike every other level, which is compared with the song. The user must be able to set
  the white limit above anything in a song. While it is on, places without light may be fully dark (`goes_dark`).
- **Nine additions to Detect**, in code and tests with generated sound only:
- **Louder hits, a range per rule, held notes and moving patches**, also at the user's request. **Tested only with made-up
  sounds, not with real songs, in the app or on the strip.** All new `LightRule` fields have defaults, so older rules play as before.
  - `hit_strength.rs`: how far a hit rises above the sound before it, compared with the strongest recent one, which halves
    every 15 s. It can still grow for 50 ms after the hit. A predicted beat uses the mean of the last four beats until it is heard.
  - `RuleRanges` (`music_rules.rs`) gives each different range a place. The listener measures its level, hits and held note
    there, and `HitRange::RuleRange(place)` is its hit. A held note without a range uses 300 to 3000 Hz.
  - `held_notes.rs` runs only if a rule needs it. For *This computer* it keeps the center of the stereo sound. A centered
    instrument passes for a voice. In a prototype, a quiet voice among chords was heard for only 0.8 of 3.2 s.
  - `RuleEffect::Patches` mixes colors where patches of several rules meet; everywhere else the brightest rule wins.
  - *Colors that follow the song* (`SONG_RULES`) and the built-in look *Follow the Song* have the same three rules.
  - `loudness_changes.rs` finds pauses, sudden loud moments and the energy; `stereo.rs` measures the left and right
    channel, which `sound_input.rs` passes beside the mono sound; `tempo_help.rs` applies half, double and the tapped
    tempo, and leaves out beats that do not fit it. The own range is measured in `SoundAnalyzer::set_own_range`.
  - `mark_beat` passes a tap or **This is beat 1** to the running input. It is not a saved setting.
  - `sound-levels` sends one graph for each kind of sound in every step, in the order of `GRAPH_LABELS` in
    `BeatGraph.tsx` and the array in `sound_listener.rs`. Keep both orders the same.
  - The ready-made settings and Reset are only in the interface, in `detectPresets.ts`.
- **More detection**, in code and tests with generated sound only, **not yet tried with
  real songs, in the app or on the strip**:
  - `music/sound_listener.rs` turns samples into `LiveSound` and has no sound device, so tests can feed it a song.
    `sound_input.rs` only opens the device. All that changes the analysis is one `ListenSettings`, made by
    `MusicSettings::listening()`. New options go in `DetectSettings` (`detect_settings.rs`), whose defaults must detect
    as before, since old looks load with them.
  - `drum_detection.rs` (kick, snare, hi-hat), `section_detection.rs` (build-up, break, drop), `bar_tracking.rs` (the
    first beat of three or four) and `bass_and_chords.rs`. Their limits at the top of each file were set with generated drums
    and tones, so real songs may need other values.
  - `HitRange` lists everything that a rule can flash on, in one order for all counts. The styles only use the first three.
  - The app listens only between Start and Stop. Listening before Start was built and taken out again on the user's
    decision. The sound meter and the beat graph show on every tool that listens, which is only
    Music now (`LISTENING_TOOLS` in `Studio.tsx`), say whether the app listens, and rest while it does not.
- The 13 unused commands (`last_ip`, `device_info`, `device_effect`, `available_effects`,
  `list_presets`, `create_preset`, `delete_preset_cmd`, `apply_preset`, `list_schedules`,
  `create_schedule`, `update_schedule`, `delete_schedule_cmd` and `toggle_schedule`) were removed on
  the user's decision, along with the scheduler, presets and schedules. Old files on disk, such as
  `data/presets.json`, `data/schedules.json` and the settings file, are left alone.

## Next steps

In this order, unless the user says otherwise:

0. **Color layouts for Music**, agreed on 2026-12-23. First the user tries the regrouped tab, may change the plan,
   and tests steps 5 to 8 on the strip. Then:
   - Ready-made layouts in the Colors part: Blocks (as `spread` in `color_sets.rs` does now), Stripes, Mirrored from
     the middle and Smooth blend, with a preview grid. Saved with looks; old looks load as Blocks. Smooth blend is off
     with **Only my colors**. *On the strip now* and saved designs keep their own places.
   - My layout: painted on a grid like the one in `PaintStrip.tsx`, saved as palette positions instead of colors.
   - Styles stay in React: a layout says where the colors are, a style how the music moves them.
1. **Review the Gallery changes:** `look_history.rs`, `surprise_generator.rs`, `music/color_sets.rs`,
   `GallerySurprise.tsx`, `LookCard.tsx` and `Gallery.tsx`.
2. **A real build:** `npm run build` has not been tried recently, and there is no installed app yet.
   The AppImage step may need extra packages.
3. **The screenshot** in `docs/` shows an old layout.

Other ideas, not agreed: moods as a Gallery filter, colour cycles, following a prepared song that
plays elsewhere, several strips at once, finding a strip whose IP address changed, and offering the
`tapo` patches to its author.

### Still to try in the app

The nine additions to **Detect** passed tests with generated sound and a check of the screens with pretend sound,
and are **not yet tried with real songs or on the strip**. The values of the ready-made settings are a first guess.

- [ ] Detect feels easy to follow with the groups closed, and **Reacts to** clearly calms or livens Sparkle and Drums
- [ ] With Pulse, **Reacts to** at the left flashes only on strong beats after some bars, and in the middle as before
- [ ] Graph: each sound shows its own curve and dots, and dragging its line moves its strength slider
- [ ] The lights beside the settings flash with their sounds; Dance, Rock, Calm and Voice and guitar suit such songs
- [ ] Half, Double and Tap the beat give the right BPM, and This is beat 1 moves the count to that beat
- [ ] My range on Deep bass follows the kick or bass; Go dark when the music stops works between songs
- [ ] Sudden loud moment and Energy fit what you hear
- [ ] Light each side: a sound on the left fills the first half, on this Mac too (it needs stereo sound from the system)

- [ ] React: the previews look like what the strip does, and move smoothly while music plays
- [ ] Wave, Ripple and Trail keep their own start and speed, and **Reset** brings back only the chosen pattern
- [ ] Sparkle with fast hi-hats: Smooth fades visibly slower than Sharp
- [ ] Calm music with Sparkle shows the note about missing high hits, and Level does not
- [ ] **Light each side** keeps the pattern that played, and turning it off takes the two rules away
- [ ] *Colors that follow the song*: beats flash green, louder ones brighter; orange follows the bass; red grows with a long sung note
- [ ] *Held note* with real songs, which go into `local-test-files/`: a clear singer, a quiet singer, and a song without singing
- [ ] *Louder hits shine brighter* shows a clear difference between soft and loud beats
- [ ] Two rules with different ranges follow different instruments
- [ ] Patches move slowly and without jumps, and orange and red mix where they meet
- [ ] My rules: every sentence matches what the strip does, also for the rarer sounds
- [ ] **Dark when quiet, white when loud**: a quiet part is dark, and the loudest part turns white without flicker
- [ ] A **White above** higher than the song never shows white, and **This is the loudest** sets it to a loud moment
- [ ] **Add rule**: each idea works with a real song, and its preview looks like the strip
- [ ] Virtual strip: **Use a virtual strip** works from the Devices list and without signing in, and is still there after a restart
- [ ] **Large view** opens, stays in front, follows Paint, Gallery, Music and Play, and closes without stopping the music
- [ ] Removing the virtual strip or logging out closes the window and, without an account, shows the sign-in screen
- [ ] The virtual strip can be opened as soon as the app opens, also when the saved real strips do not answer
- [ ] The sound meter and the beat graph show on Music only, say whether the app listens, rest before **Start** and after **Stop**, and move in between
- [ ] Kick, Snare and Hi-hat light up with the right drums in real songs. If not, tune `drum_detection.rs`
- [ ] Build-up, Break and Drop fit a dance song, and **Bar** counts from the right beat
- [ ] Turning off notes and choosing a key change the note that is picked
- [ ] Rules with the new sounds light the strip, and older looks look the same
- [ ] Music: the sound meter is below the strip in a wide window, and behind **More** in a small one
- [ ] Every setting is found in its new part, changes the lights while music plays, and is remembered
- [ ] The **?** explanations open with the mouse, a click and the keyboard, and read clearly

### Still to try on the real strip

Music steps 1, 2, 3 and 4 have been tried and reported as all fine. Steps 5, 6, 7 and 8 have not
been tried on the strip yet.

Step 8 (Play, echo, instrument, vibration):

- [ ] Play, **Hold**: play A, S, D: each color spreads from the middle and stays, while the one before fades; editing a color shows it the same way
- [ ] Play, **Blink** and **Blend** at a slow, middle and the fastest speed, Sharp and Smooth, One color and Side by side
- [ ] **Tap the beat** follows a song
- [ ] **Echo** off, middle and longest are clearly different
- [ ] Letters and numbers feel quick enough; short taps are seen; two keys at once work; clicking the pads works
- [ ] **Tremble** low and full, slow and fast; **Vividness** pale and strong
- [ ] Stop brings the earlier lights back; Play goes on with the window closed; starting Music or a show replaces it
- [ ] The same echo, keys, Tremble and Vividness over Music: colors never mix
- [ ] **White flash on beats** (Pulse style): white at the peak, then only my colors
- [ ] **Tint beats to the note**: the color closest to the note stays bright, the others dim
- [ ] A music look saved with echo and Tremble starts with them from the Gallery

Music step 7 (the five fixes):

- [ ] Bass, middle and high hits with a Next color rule go through all four colors in order and wrap around; Test moves one color forward
- [ ] A pause longer than 8 seconds does not jump a Next color rule back
- [ ] **Sharp ↔ Smooth** appears in the main settings for Pulse, Sparkle, Drums and *Next color on the beat*, and in Settings for Flash, Sparkle and Next color rules; it is hidden where it does nothing
- [ ] At 90, 120 and 160 BPM, every 1, 2 and 4 beats, Sharp, middle and Smooth all dim to half or less between flashes and peak on the beat
- [ ] Old looks with Hold 500, Fade 2000 or Rise 500 now flash and dim on time; old saved looks and remembered choices still load
- [ ] Switching between Pulse and **My rules** looks the same, for the new slider, for old Hold/Fade looks and for a built-in look such as *Disco Beat*, also with **White flash on beats**
- [ ] Sharp, middle and Smooth look clearly different, and most of all when flashing every 4 beats
- [ ] An old look shows *Older timing* on the slider until it is moved
- [ ] After **Test** on a beat rule, smooth color changes still blend instead of jumping
- [ ] A White rule needs **White flash on beats**, with the reason and a button that turns it on
- [ ] Next color on the beat, Smooth: the new color spreads from the center and every segment is one of the chosen colors
- [ ] The strip still stays within 3 large flashes per second, and saving/loading a music look keeps the new value

Music step 5:

- [ ] Each new color change with a song: *Notes as light*, *Notes from my colours* and *Follow mood*
- [ ] The note and key in the Sound meter with a song in a known key
- [ ] *Find beats in the drums only*, on and off, with a song
- [ ] The three new rule sounds (*Note*, *Drums*, *Melody*) and *Colour of the note*
- [ ] An automatic show of a major song and of a minor song
- [ ] Old looks and saved shows load and behave as before with the switch off

These other behaviors are not confirmed:

- [ ] Music **My colors** and **Random** while listening, with a slow and a fast song
- [ ] Music combinations: the old colors are the first one; New, rename, Duplicate and Delete; each with My colors or Ready-made; clicking another one while music plays changes the strip, and all are still there after a restart
- [ ] A look or **Surprise me** shows a temporary combination, the next one replaces it, and **Keep** keeps it
- [ ] **Keep these colors** with Random keeps exactly what the strip shows; **Copy to edit** with Disco
- [ ] Color editor in Music, Play and Show: the three whites on the strip, the arrows and **Undo**
- [ ] Music **Ready-made**, beside My colors, shows its list with Random first, starts and is remembered; **New random colors** changes them while music plays (and Show preset dropdown)
- [ ] Music: Notes as light and Follow mood stay strictly within the selected colors
- [ ] Music extras each on by itself (White flash on beats, Tint beats to the note)
- [ ] Show **My colors** with both extras off: only the chosen colors appear
- [ ] Each Show extra button on its own (white flash, note tint), and **Random** / a preset
- [ ] Saving a music look with My colors, then starting it from the Gallery
- [ ] A Beat Saber map, an automatic show, and playing a saved show from the Gallery
- [ ] Unplugging the strip: the panel and the log say so once, and it recovers by itself
- [ ] Gallery: each filter, search by colour, Edit, Use with music, and Surprise me with each filter
- [ ] Back to the previous look, over several kinds of looks
- [ ] The panel in all three layouts: side by side, on top, and one line
- [ ] Detailed logging for some minutes: private values are always `[hidden]`
- [ ] Leaving the app open overnight, then painting: the session is renewed

After removing the unused commands:

- [ ] The app starts, and saved strips connect by themselves
- [ ] Add a strip by its IP address: it connects and is remembered after a restart
- [ ] A colour, a white, a scene, painting, music and a show still work
- [ ] The tray's power and brightness still work
- [ ] The log shows no errors about schedules, presets or missing commands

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

- **Two physical strips on an L930-10:** TP-Link's L930-10 package has two 5 m pieces
  controlled simultaneously by one controller (the app only sees model `L930`). Painting the
  first 25 zones blue and the other 25 off lights the first half of **both** pieces blue and
  their second half off, so the controller applies the same 50 zone states to both pieces.
  They cannot be given different lights or treated as one 100-segment strip. A strip layout
  setting was considered and rejected for this reason.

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
- **The virtual strip** (`virtual_strip.rs`) is a third `DeviceHandle` with the reserved address `virtual-strip`, so
  everything above it is the same code as for a real strip. It needs no login, and the tray prefers a real strip.
  The tests' `FakeStrip` shares its `apply_write`. It proves nothing about the real strip's look or timing.
- **The password** is only in memory and, with "Remember me", in the system keychain. It never goes to a
  file, a log or the interface.
- **The microphone never starts by itself.** It needs **Start**. A music look does not say what to listen to, and Surprise me
  never changes it.
- **At most 3 large flashes per second,** applied to the final frames in `music/flash_limit.rs`.
- **Next-color rules** use monotonic per-session hit counts per range and a beat pulse count, so
  history pruning and pauses cannot send colors back. **Sharp ↔ Smooth** is optional (`None` keeps
  old timing); old shapes and rules are still limited by the measured time between flashes.
  The smoothest flash falls to about an eighth (`SMOOTHEST_BEFORE_NEXT_FLASH` in `beat_clock.rs`):
  slower fades made the flash limiter hold back frames from 120 BPM. Heard beats and hits use the
  shortest of the last 3 gaps, less one frame. The Test button counts as a beat, so `StylePulse`
  counts can be ahead of the beat clock.
  **Only my colors** blocks Colour of the note rules, and White unless **White flash on beats** is on; when off, mixing uses
  `live_scenes/color_mixing.rs::mix`, while strict colors spreads from the center to stay palette-only.
- **Echo, played colors and vibration** come after the style and before the flash limiter, in that order. With
  **Only my colors** nothing mixes: the echo stays on every second segment, and Tremble changes the brightness,
  by less than the limiter counts as a flash. The note tint then dims the colors farther from the note.
- **Music colour reactions** apply to the palette before the style renders it, in
  `music/color_reaction.rs`. Beat colour steps use the visible pulses counted once in
  `beat_clock.rs`, never going back across prediction switches. Dark segments stay dark. Vivid and
  Neon are music colour sets only, not scenes; `color_sets()` stays the six old scenes for
  automatic shows, now chosen per section by mood (three warmest for major, three coolest for
  minor, all six otherwise) with beat colors tinted halfway to the beat note. *Follow mood* has no
  rule equivalent; switching to **My rules** says so. *Find beats in the drums only* is off by
  default so old looks behave as before.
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

- **macOS app identity, signing and permissions:** `npm run dev` on macOS uses the Cargo runner in `src-tauri/.cargo/config.toml` (`src-tauri/scripts/run-dev-macos.sh`) to put the debug binary in `src-tauri/target/debug/Tapo Controller.app`, sign it and launch it with `open -n -W`. macOS therefore treats it as Tapo Controller, in the Dock, Cmd+Tab and Privacy & Security, and asks the app itself for Local Network, Microphone and System Audio according to `src-tauri/Info.plist`. If no identity exists, the first `npm run dev` creates the local self-signed code-signing certificate in the login keychain automatically; `npm run setup:mac-signing` does the same explicitly if needed. Trust settings are not changed, and the certificate and key are never in the repository. `APPLE_SIGNING_IDENTITY` and an Apple Development identity are preferred. With that certificate the designated requirement is `identifier "com.bartag.tapo-controller" and certificate root = H"..."`, stable across rebuilds. Without any identity the script signs ad-hoc and prints one line that permissions may be asked again with the setup command. The dev bundle does not use the hardened runtime; release builds do, with `src-tauri/Entitlements.plist` providing `com.apple.security.device.audio-input`. macOS native decorations, the overlay title bar and full screen come from `src-tauri/tauri.macos.conf.json`; `TitleBar.tsx` makes room for the traffic lights only on macOS and hides the custom window buttons. Closing from full screen leaves full screen first and then hides to the tray, and `RunEvent::Reopen` shows the window again from the Dock.
- **Keychain on macOS:** the login is stored with the `keyring` crate. In an isolated keychain test, an item created by a self-signed-certificate build was readable by a rebuild with a different binary hash and the same identifier and certificate, without a prompt; the ACL stores the stable designated requirement. An item saved earlier by the old ad-hoc raw binary has a requirement tied to that old binary's hash, so macOS may ask once after switching to the bundle/signing identity. This was not worked around.
- **Log files:** on macOS `~/Library/Logs/com.bartag.tapo-controller/`, on Windows `%LOCALAPPDATA%\com.bartag.tapo-controller\logs\`, and on Linux `~/.local/share/com.bartag.tapo-controller/logs/`. Start there for any failure.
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
