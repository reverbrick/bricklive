# BrickLive

**Livecoding on the TrimUI Brick, without typing.** BrickLive is a [glicol](https://github.com/chaosprint/glicol) editor for the handheld. The score is real glicol code, but you never type it letter by letter: you pick nodes from a dictionary and step numbers, notes and references with the d-pad, tracker style. glicol's Rust engine runs in the app and writes straight to the Brick's codec.

It's a sibling of [BrickCollider](https://github.com/reverbrick/brickcollider) and shares its screen, button and build code.

| | |
|---|---|
| ![The editor: the demo score as rows of nodes, playing LIVE](docs/screens/editor.png) | ![The dictionary: every node, with what it does and its arguments](docs/screens/dictionary.png) |
| **The editor.** One row per node, coloured by kind. The cursor is the cyan cell, and the help line says what it edits. | **The dictionary.** Press A on a node name or `+` to pick from every node. The panel shows what the node does, its range and an example. |

## How it plays

- **Rows and cells.** Each node of a chain is a row, and every word in it is a cell you can move to: line names, node names, numbers, notes and references.
- **The dictionary.** Press A on a node name, or on `+` at the end of a chain, to open a list of all the nodes. They're grouped as sources, sequencing, synths, drums, filters, envelopes, math, effects and mixing. A panel shows what the selected node does, its arguments and ranges, and an example.
- **Values.** Hold A and use the d-pad to change the value under the cursor.
  - Every number has a fixed fine step (A + left/right) and a coarse step ten times it (A + up/down). Holding X makes either a hundred times bigger, to travel far. The help line shows the steps of the number under the cursor.

    | Numbers | Fine | Coarse | X + fine | X + coarse |
    |---|---|---|---|---|
    | frequencies (Hz) | 0.01 | 0.1 | 1 | 10 |
    | cutoffs (Hz), delay times (ms) | 0.1 | 1 | 10 | 100 |
    | attack, decay, release (seconds), onepole rate | 0.001 | 0.01 | 0.1 | 1 |
    | everything else (levels, mix, q, speed, pan…) | 0.01 | 0.1 | 1 | 10 |
    | whole numbers (seed, samples) | 1 | 10 | 100 | 1000 |

    Stepping across zero stops at zero.
  - Notes move a semitone at a time (up/down: an octave).
  - Node names switch to the next node of the same kind (up/down: the next kind). Numbers carry over where they fit.
  - Line names cycle through `o`, `~a` … `~z`, `~bass` and so on, and every reference to the line is renamed with it.
- **Live and pending changes.**
  - Changing a value while the score plays is heard at once, as with a knob.
  - Structural edits (adding, deleting or replacing nodes) wait for **START**, glicol's run. The header then shows EDITED.
  - glicol diffs the new code against the running graph, so unchanged lines keep playing.
- **Errors.** Bad code never stops the sound. The header shows ERROR and the help line shows glicol's message, and the last good code keeps playing.

| Input | Action |
|---|---|
| **D-pad** | Move the cursor |
| **A held + left / right** | Fine step |
| **A held + up / down** | Coarse step (10× fine) |
| **+ X held** | Steps 100× bigger, to travel far |
| **A** (tap) | Open the dictionary on a node name or `+`. Choose a line (`~name`) for an argument that takes a signal. On a note, switch between rest and note. On `+` after steps, add a step |
| **B held + A** | Delete what's under the cursor (a number goes back to its default) |
| **SELECT + A** | On a node: insert a node before it. On a note: divide its step (`60` → `60+60`) |
| **START** | Run the score, or stop it if it's already live |
| **SELECT** (tap) | Open SCORES: every score, plus NEW SCORE |
| **L1 / R1** | Previous / next score |
| **Volume buttons** | System volume |
| **SELECT + START** | Quit |

## Scores

Scores are plain glicol text files, kept in `BrickLive/scores/*.glicol` on the SD card:
- The first line is a `// bpm 120` comment, and the rest runs unchanged in glicol's web editor.
- Code BrickLive doesn't know, such as `meta` or `eval` scripts, is kept as text: you can see it and delete it, and it still runs.
- A score is saved when you run it, switch scores or quit.
- The examples in [examples/](examples/) are copied into `scores/` once, so a deploy never overwrites your scores. To get a newer version of one, delete your copy on the SD card.

## Examples

25 scores come with the app, grouped by name in SCORES. Each one plays without clipping, even with every part turned up; `all_play` tests this. A step of a `seq` lasts a bar ÷ (speed × steps), and a bar is 4 beats: `speed 4.0 >> seq 60` is a kick on every beat, and `speed 1.0` with 8 steps is eighth notes.

**Starters**, small scores to build from:

| Score | What it is |
|---|---|
| `start-beat` | kick on every beat, snare on 2 and 4, off-beat hats |
| `start-bass` | a saw bass line through a low-pass, with a kick |
| `start-pad` | an A minor chord of three saws, a slow LFO on the filter |
| `start-melody` | a triangle lead with an echo line |
| `start-chords` | Am F C G as three voices and a bass, one chord every half bar |
| `demo`, `acid`, `drone` | the first three examples |

**Ideas**, one technique each:

| Score | Technique |
|---|---|
| `idea-wobble` | an LFO line (`~wob`) as the filter cutoff |
| `idea-tremolo` | `mul ~trem`: volume moved by an LFO |
| `idea-autopan` | `pan ~side`: position moved by an LFO |
| `idea-echo` | echoes as lines: `~e1` delays the lead, `~e2` delays `~e1`, … |
| `idea-pluck` | `imp >> envperc` as an envelope for an oscillator |
| `idea-fm` | a sine whose frequency is another sine |
| `idea-riser` | noise through a slowly sweeping filter |
| `idea-poly` | 4 against 3 against 5: seqs of different lengths over one bar |
| `idea-rolls` | divided steps (`60+60+60`) for rolls and fills |
| `idea-stereo` | `balance`: two saws a little out of tune, left and right |
| `idea-shimmer` | all-pass filters in a row, then plate reverb |

**Live templates**, for playing a set. Only the kick (or the drone) plays at first; every other part ends in `mul 0.0`, its fader. Hold A on the 0.0 and press up to raise it by 0.1 at a time, or right by 0.01. Down takes it out again. Each score's `o` line ends in a master `mul`, the master fader.

| Score | BPM | Parts |
|---|---|---|
| `live-techno` | 130 | kick, hat, clap, bass with a moving filter, stab, noise sweep |
| `live-house` | 122 | kick, hat, shaker, clap, bass, three chord voices |
| `live-acid` | 135 | kick, hat, clap, a resonant acid line, its echo |
| `live-dnb` | 172 | two-step kick, snare, ghost snares, hat, sub bass, reese bass |
| `live-dub` | 140 | one-drop kick and rim, skank chord with three echoes, bass, hat |
| `live-ambient` | 70 | drone, fifth, a ping and its echo, wind, slow notes |

Ways to play them: bring parts in one at a time, take the kick out for a break, move a filter cutoff or the LFO's speed, or change a note in a `seq`: it's heard on the next pass, in time.

## Install

You need a TrimUI Brick running NextUI, connected over USB with adb enabled. On the Mac you need `adb` and `gh`.

```bash
scripts/deploy.sh
```

This downloads the latest CI build, pushes it to `/mnt/SDCARD/BrickLive` and installs **Tools → BrickLive**.

## How it's built

- **Audio.** glicol renders blocks of 128 frames on a realtime thread. They're written to ALSA `hw:0,0` at 48 kHz, 3 periods (8 ms), with no JACK and no system mixer.
  - libasound is loaded at run time, so the build needs no ALSA headers.
  - A panic inside glicol rebuilds the engine from the last good code.
- **glicol's parser is patched.** [vendor/glicol_parser](vendor/glicol_parser) holds the parser from glicol's main branch with one fix:
  - glicol's sequencer reads each `seq` event's time as a fraction of the bar, but the parser gives the step number;
  - so upstream, every step after the first never fires and a whole bar plays at once;
  - the copy divides by the number of steps, and `seq_steps_spread_over_the_bar` tests it by rendering real audio.
- **glicol's engine is patched too, so edits stay in time.** Upstream, changing any value in a node rebuilds that node, and a rebuilt `seq` starts again from its first step, out of time with the rest. [vendor/glicol](vendor/glicol) instead:
  - updates a node in place when only its values changed;
  - starts a new or rebuilt `seq` at the engine's current position in the bar.
  
  [vendor/glicol_synth](vendor/glicol_synth) makes a new envelope start silent, so swapping a synth doesn't play a stray note. `edits_stay_in_time` renders audio, edits the score mid-bar and checks that every onset stays on the grid.
- **CI** ([.github/workflows/build.yml](.github/workflows/build.yml)) cross-compiles for aarch64 on x86 runners inside Debian 11. Its glibc 2.31 is older than the Brick's 2.33. It also:
  - runs the tests, which include checking that every dictionary node with its defaults is code glicol accepts;
  - checks the example scores;
  - uploads an SD-card-ready `BrickLive/` folder.
- **Command line:**

  ```bash
  bricklive --check score.glicol
  ```

  ```bash
  bricklive --bench score.glicol 10
  ```

  `--check` asks glicol whether it accepts a score. `--bench` measures how much of real time the engine needs for it on this CPU.

```
src/main.rs     the app: modes, buttons, drawing, files
src/editor.rs   layout as rows of cells, cursor, the edits
src/dict.rs     the node dictionary: arguments, ranges, steps
src/score.rs    score <-> glicol text
src/audio.rs    glicol engine thread, ALSA output (dlopen)
src/fb.rs, font.rs, input.rs, browser.rs   from BrickCollider: framebuffer, font, buttons, list
```

glicol is © Qichao Lan, MIT licence.
