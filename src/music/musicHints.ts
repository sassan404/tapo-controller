import type { HintText } from '../components/Hint';

/** The explanations behind the question marks of Music, Play and the sound meter, all in one place. */
export const HINTS = {
  // Listen
  surprise: { text: 'Picks another style and new colors that suit each other, and starts the music if it is off. Your sliders and what the app listens to stay as they are. It turns My rules off, but keeps the rules.' },
  source: {
    text: 'Where the music comes from.',
    options: {
      'This computer': 'what your computer plays. The microphone stays off.',
      Room: 'what the microphone hears, for music from a speaker or an instrument.',
    },
  },
  lightDelay: { text: 'How long the strip takes to light up after the app tells it to. The app sends the beats that it predicts earlier by this much. Higher: the lights come earlier. Lower: they come later. It is kept for each strip.' },

  // Detect
  detectPresets: {
    text: 'Sets how strong sounds must be for a kind of music. Pick the closest one, and adjust it with Reacts to. Your notes, key, tempo, bar and range stay as they are.',
    options: {
      Dance: 'strong drums, build-ups and drops.',
      Rock: 'loud drums and guitars, where only clear hits count.',
      Calm: 'few hits, so the lights stay quiet.',
      'Voice and guitar': 'music without drums. It turns the drums off.',
      Reset: 'everything in Detect back to how it was at first, with your notes, key, tempo, bar and range too.',
    },
  },
  reactsTo: { text: 'How strong a sound must be to count. Left: only the strongest, for calmer lights. Right: soft sounds too, for livelier ones. It moves the strengths of the beats, drums, hits, your range, song parts and sudden loud moments together, and keeps the differences that you set between them. It shows only while your lights use one of these.' },
  beatGraph: { text: 'The last 6 seconds of one kind of sound, while the music lights run. It shows the beats, or the sounds of Drums and hits or My range while you have that open. The curve is how much each moment stands out from the sound just before it, the yellow line is how much it needs, and each dot is a beat or a hit. Drag the line up for fewer, or down for more. It is the same setting as the strength slider of that sound. For Beats it switches to My line.' },
  tempoHelp: {
    text: 'Helps when the app counts at the wrong speed. It still needs to hear beats, and places them in your tempo.',
    options: {
      Half: 'when it counts twice as fast as you do. Every other beat is left out.',
      Double: 'when it counts half as fast. Above 160 beats a minute the lights use every other beat, to stay calm.',
      'Tap the beat': 'press it in time with the music, 4 times or more. Your tempo stays for the next songs too, until you press another choice.',
    },
  },
  barHelp: {
    text: 'Helps the app count the beats of each bar, for First beat of a bar in My rules. It needs a steady tempo.',
    options: {
      '3 beats': 'for a waltz.',
      '4 beats': 'for most music.',
      'This is beat 1': 'press it on the first beat of a bar when the count starts in the wrong place. It holds until the tempo is lost, such as at the end of the song.',
    },
  },
  ownRange: { text: 'Your own part of the sound, from low to high, such as only the deep bass. My rules can use how loud it is, or each hit in it, when they choose As in Detect. Low strength: soft hits count too. High: only the strongest. Loud drums reach a little into other ranges, so raise the strength if they set it off. Very narrow deep ranges sound alike to the app.' },
  pauses: { text: 'Turns the lights off when the music goes silent, and on again at the first sound. This sets how long the silence has to be. Short: also brief stops inside a song. Long: only when the music has really stopped.' },
  loudJump: { text: 'How large a jump in volume counts as a sudden loud moment, compared with the 2 seconds before. Low: only from quiet to loud. High: smaller jumps too. Energy is something else: how lively the last seconds are compared with the last minutes, for slow changes.' },
  sides: { text: 'How loud the left and the right side of the sound are. Many songs are nearly the same on both sides, so it shows best with stereo effects, games and films. The left side lights the half where the strip begins. If yours is mounted the other way round, swap the areas in My rules.' },
  beats: {
    text: 'How the app decides that something is a beat.',
    options: {
      Automatic: 'the app adapts to the music, and predicts the next beat when the tempo is steady. Best for most songs.',
      'My line': 'only sounds above the line that you set count. It predicts nothing, so the lights can follow slightly later.',
    },
  },
  beatSensitivity: { text: 'How strong a beat must be. In the middle, the app predicts every beat of a steady song. Low: only the strong beats flash, such as every second one, and it takes some bars to find where they repeat. High: soft beats fill the gaps where no strong one is heard. In a steady song with clear beats, high changes little, as every beat already flashes.' },
  beatSounds: { text: 'Which part of the sound My line watches. Bass follows a kick drum, Middle follows voices and snares, High follows cymbals, and All follows everything.' },
  shortestGap: { text: 'The shortest time between two beats. Low: fast beats all count. High: beats that come too soon are skipped, which calms the lights. 500 ms is 120 beats per minute.' },
  drumBeats: { text: 'Leaves out singing and long notes when it looks for beats and hits. Turn it on when a melody sets off beats, and off for music without drums.' },
  hitStrength: { text: 'How much a bass, middle or high sound must stand out to count as a hit. Low: many hits, also soft ones. High: only the strongest. The styles Sparkle and Drums and the hit sounds in My rules use it. Kick, snare and hi-hat have their own.' },
  drumKit: {
    text: 'Which drums the app looks for, each with its own strength. Low strength: soft hits count too. High: only the strongest. It tells them apart by their sound, so a clap or a rim can pass for a snare. A hi-hat that plays together with a snare is often missed.',
    options: {
      Kick: 'the deep thump of the bass drum.',
      Snare: 'the sharp crack that often plays on the second and fourth beat.',
      'Hi-hat': 'the short hiss of the small cymbals.',
    },
  },
  hitGap: { text: 'After a hit, the same kind of hit is ignored for this long. Low: fast rolls count as many hits. High: calmer lights. The strip can show 7 or 8 changes a second, so below about 130 ms not every hit gets its own light. It works for the drums and for bass, middle and high hits.' },
  notes: { text: 'Which notes count when the lights follow the notes. The line at the bottom of each note shows how strongly it sounds now, and turns yellow for the note that the app picked. Turn off notes that you want it to ignore.' },
  key: {
    text: 'The scale of the song.',
    options: {
      'Find it': 'the app works it out from the notes, after some seconds of music. It can mix up keys that share most of their notes, such as C major and A minor.',
      'A key': 'choose it if you know it, or if the app finds a wrong one.',
      'Ignore notes outside the key': 'leaves out notes that do not belong to the scale, which are often wrong guesses.',
    },
  },
  noteClarity: { text: 'How much a note must stand out from the others. Low: it always picks a note, also in busy music. High: only clear notes count, such as one instrument or a voice alone.' },
  sections: {
    text: 'How large a change in the song has to be. Low: only big ones. High: small ones too, with more mistakes. It suits dance music best.',
    options: {
      'Build-up': 'the music keeps getting louder or brighter for some seconds.',
      Break: 'the bass goes away while the music goes on.',
      Drop: 'the bass comes back after at least 3 seconds without it.',
    },
  },
  sensitivity: { text: 'How much louder than the background noise the music must be. High: quiet music counts too, but noise may as well. Low: only clearly louder music counts. It is only for the microphone.' },

  // Colors
  colors: {
    text: 'Which colors the music plays with. Only these show. Keep several combinations and click one to play it, also while music plays. Each uses your own colors or ready-made ones. The arrows change their order. A temporary one comes from a look, a scene or a surprise, and the next takes its place unless you keep it.',
    options: {
      'My colors': 'the ones you pick, up to 8. Their order is their order along the strip.',
      'Ready-made': 'colors from a list. Random lets the app pick colors that suit each other. The others are the colors of a scene, or of what was on the strip. A copy of them can be edited.',
    },
  },

  // React
  flashEvery: { text: 'How many beats pass between two flashes. With 1 every beat flashes, with 4 only every fourth, which is much calmer.' },
  colorChange: {
    text: 'What makes the colors change places. Only your chosen colors show.',
    options: {
      'On the beat': 'each part takes the next color on a beat.',
      'With the sound': 'the sound moves the colors to one end of your palette or the other.',
      'With the notes': 'each note has its own place in your palette.',
      'With the mood': 'towards your warmest color for bright music, and your coolest for sad music. It moves slowly.',
      Stay: 'the colors stay where they are, and only the light moves.',
    },
  },
  colorSound: {
    text: 'What part of the sound the colors follow.',
    options: {
      'Low to high': 'deep sounds move the colors to the first ones of your palette, bright sounds to the last.',
      'Quiet to loud': 'the same, from quiet to loud.',
    },
  },
  colorEvery: { text: 'How many beats pass before the colors change. With Pulse they change together with a flash, so never more often than it flashes.' },
  strength: { text: 'How much the lights dim where nothing happens. Low: everything stays bright and the changes are gentle. High: quiet parts get almost dark, so the active parts stand out.' },
  colorAmount: { text: 'How far the sound moves the colors. Low: they stay close to their places. High: more of the strip takes the same color, until it all shows one color at a time.' },
  smoothness: { text: 'How quickly flashes fade and colors change. Sharp: short and sudden. Smooth: a slow fade that ends in time for the next beat.' },
  whiteFlash: { text: 'The peak of a beat is white. It works with Pulse and with beat flashes in My rules, and lets rules use White.' },
  noteTint: { text: 'The color closest to the note that plays stays bright, and the others dim. It works with every pattern, not only on beats, and shows most with several different colors.' },
  loudnessLimits: { text: 'The quieter the music, the darker the whole strip, down to fully dark. The loudest moments turn white. Between them you see your colors. It works with every pattern. The levels are not compared with the song, so if you change the volume of the music, you may need to set them again.' },
  darkBelow: { text: 'Below this loudness the strip is fully dark. Above it the colors get brighter, and are at full brightness halfway to White above.' },
  whiteAbove: { text: 'At this loudness the whole strip is white, and it starts to turn white a little before. Set it higher than your song ever gets, and it hardly turns white. At the right end it never does.' },
  darkInPauses: { text: 'The lights go out in a silence, and come back at the first sound.' },
  echo: { text: 'How long the earlier color stays after a change, from 0.4 to 4 seconds. Low: the change is clear. High: old and new colors overlap for longer.' },
  vividness: { text: 'How strong the colors are. In the middle they are as you picked them. Lower makes them paler, higher makes them stronger. White stays white.' },
  tremble: { text: 'A small, steady shiver that runs along the strip. Low: barely visible. High: clearly moving. It changes the shade of the colors, or in Music only their brightness, so that no other colors appear.' },
  trembleSpeed: { text: 'How often the shiver repeats each second. Low: a slow wave. High: a nervous flutter. It does nothing while Tremble is off.' },

  // Settings of single styles
  ruleEvery: { text: 'How many beats pass before the rule does it again. With 4 beats it is much calmer than with 1.' },
  ruleColor: {
    text: 'The color of the light that this rule makes.',
    options: {
      'As on the strip': 'each place keeps its own color, also while the colors move.',
      White: 'only white, which needs White flash on beats.',
      'Color 1, 2 and so on': 'only this one of your colors.',
    },
  },
  ruleRange: { text: 'Which part of the sound the rule follows, from deep to high. Each rule can have its own. Voices is where most singing is. As in Detect uses My range, which several rules can share.' },
  louderIsBrighter: { text: 'A soft hit makes a dim light and a loud one a bright light, compared with the strongest hits of the last seconds. Very soft hits may not be noticed at all. While the app predicts the beats, it guesses how loud the next one will be.' },
  softestHit: { text: 'How bright the softest hits are. At 0% they are hardly visible.' },
  patchCount: { text: 'How many patches wander along the strip. Few: clear, separate spots. Many: they often meet.' },
  spotSize: { text: 'How many lights each spot covers. The strip has 50 segments, so 10 are a fifth of it. Patches also get larger with the sound.' },
  growSeconds: { text: 'How long a note has to be held until its light is at full strength. Low: it grows quickly. High: only very long notes reach the end.' },
  ruleBrightness: { text: 'How bright the rule gets at most. Where rules light the same place, the brightest shows, so a lower one stays behind the others.' },
  ruleLength: { text: 'How long the light stays after the color has passed. Low: a short stripe. High: a long glow.' },
  startFrom: { text: 'Where the movement begins. From the center it runs to both ends, and from both ends it meets in the middle.' },
  speed: { text: 'How many of the small light segments the movement passes each second. Low: slow and easy to follow. High: quick bursts.' },
  waveEvery: { text: 'How many beats pass before the next color sets off along the strip.' },
  tail: { text: 'How long the glow behind the ring is. Low: a short, sharp ring. High: a long, soft one.' },
  trailSound: { text: 'Which sound travels along the strip. Volume follows everything, and the others follow only the deep, middle or high sounds.' },
  sparkleCount: { text: 'How many places light up on each hit, such as a cymbal.' },
  bands: { text: 'Into how many parts the sound is split along the strip, from deep to high. 3: bass, middle and high in broad areas. 16: fine detail, like an equalizer.' },

  // Sound meter
  meter: {
    text: 'What the app hears right now.',
    options: {
      Beat: 'lights up on each beat.',
      'Small dots': 'light up when a bass, middle or high hit is heard.',
      Drums: 'how much of the sound is short and hard, such as drums.',
      Melody: 'how much is held notes, such as singing or strings.',
      'Build-up': 'fills while the music keeps rising.',
      'My range': 'the part of the sound that you picked in Detect.',
      Energy: 'how lively the last seconds are, compared with the last minutes.',
      'Left and Right': 'how loud each side of the sound is.',
      'Loud and Pause': 'a sudden jump in volume, and silence after music.',
      'Kick, Snare, Hi-hat': 'light up on each drum that is on.',
      'Break and Drop': 'the bass goes away, and comes back.',
      Bar: 'counts the beats of each bar, to three or four as chosen in Detect. It needs a steady tempo and some bars of music.',
      'Bass and Chord': 'the deepest note, and the chord. A small m means minor.',
      Mood: 'an estimate from the notes: warm for major, cool for minor.',
      Key: 'the scale the song seems to use. It needs some seconds of music.',
      BPM: 'beats per minute, the tempo.',
    },
  },
} satisfies Record<string, HintText>;
