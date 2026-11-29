# Wollstonecraft: specification (POC v0.1)

Mara walks home along Kestrel Avenue on a rainy night. Some men harass her.
The player chooses to ignore, confront, or fight, and builds a reputation
that changes how the next walk goes.

This document is the source of truth for the POC. Numbers here match the
code; where they differ, the code is wrong.

---

## 1. Loops

### 1.1 Encounter loop (30–90 s)

```
WALK ──► ENCOUNTER ──► CHOICE ──► RESOLVE ──► REWARD ──┐
  ▲                                                    │
  └────────────────────────────────────────────────────┘
```

| Step | Rule | Code |
|---|---|---|
| Walk | Mara walks 1.7 m/s (run 3.9 m/s) down the street (−Z), accelerating at 14 m/s² and stopping at 22 m/s². Pedestrians walk both ways. | `player::player_control`, `npc::walk_pedestrians` |
| Encounter | A man harasses her in one of 3 ways, then gets a red **!** (`Marked`) and becomes a valid opponent. | `npc::harass_trigger`, `npc::harasser_ai` |
| Choice | Ignore (walk on), Confront (**E**, within 4 m), or Strike first (any attack that hits him). | `npc::harasser_ai`, `combat::combat_resolve` |
| Resolve | Fight ends in knockout, he runs, or Mara goes down. | `combat::combat_resolve`, `player::downed_sequence` |
| Reward | Reputation, crowd reaction. | `reputation::apply_rewards`, `crowd::crowd_react` |

### 1.2 Encounter types

| Kind | Setup | Marked when | He loses interest when |
|---|---|---|---|
| **Catcall** | Leans on a wall ~15 m ahead, on her side | she is within 7 m: wolf whistle + line | she is > 8 m away for 2.5 s |
| **Follow** | Spawns 12 m behind, walks at 2.6 m/s | within 2.8 m of her | she keeps walking (away from him) for 11 s |
| **Block** | Spawns 16 m ahead, walks toward her | within 4.2 m; then he stands 1.35 m in front of her and keeps re-blocking | 8 s of her walking on / getting past |

He talks every 4–6 s while harassing (`LINES_*` in `npc.rs`). When he loses
interest: unmarked, a parting line, he walks off, and it counts as "left alone".

### 1.3 Confront

`chance he backs down = clamp(0.30 + reputation × 0.005, 0.30, 0.85)`

- **Backs down**: line, he leaves. **+6 "Talked down"**
- **Squares up**: "Or what?", fight starts.
- A **gloating** man (after Mara went down) always squares up.

### 1.4 Fight

Every move runs **startup → active → recovery**. The numbers live in one
table in `components.rs` (the `JAB`, `CROSS`, `KICK`, … constants, plus `DODGE` and `FEEL`); tuning feel means
editing that table, not logic.

| Move | Input | Startup | Active | Recovery | Reach | Damage | Knockback | Chains into (in the cancel window) |
|---|---|---|---|---|---|---|---|---|
| Jab | J / LMB | 0.10 s | 0.05 s | 0.21 s | 1.25 m | 7 | 1.6 m/s | J → Cross, K → Kick, L → Throw |
| Cross | J during a jab | 0.13 s | 0.05 s | 0.28 s | 1.30 m | 11 | 2.4 m/s | J → Jab, K → Kick, L → Throw |
| Kick | K / RMB | 0.26 s | 0.07 s | 0.37 s | 1.75 m | 15 | 3.2 m/s | J → Jab |
| Throw | L / F, only within 1.5 m | 0.58 s | 0.06 s | 0.51 s | 1.00 m | 26, knocks him down for 2.8 s | – | – |
| Block | hold Space | – | – | – | – | blocks hits from the front (1 chip damage) | – | – |
| Dodge | C / Left Alt | 0.36 s in all; invulnerable 0.02–0.26 s | | | ~1.1 m | – | – | any strike from 0.24 s |
| *His* hook | AI, 65% | 0.80 s | 0.06 s | 0.44 s | 1.45 m | 22 | 3.0 m/s | – |
| *His* jab | AI, 35% | 0.11 s | 0.05 s | 0.29 s | 1.25 m | 6 | 1.4 m/s | – |

- **Input buffer** (`input.rs`): every press waits 0.15 s and is used as soon as the current move allows it. When several presses are waiting, the newest one that can be used wins and the older action presses are dropped, so mashing never leaves a queue behind.
- **Hit window:** the strike is checked on every tick of its active window; the first contact counts.
- **Cancel windows:**
  - *Chain:* after contact (a hit or a block) the next strike can cancel the rest of the move after `cancel_on_hit` (jab 0.05 s, cross 0.07 s, kick 0.12 s). On a whiff it opens later, at `cancel_on_whiff` into the move (jab 0.24 s, cross 0.32 s, kick 0.55 s). Presses that aren't a chain wait for the move to end.
  - *Defend:* a dodge, or a held block in a fight, cancels recovery after `defend_cancel` (jab 0, cross 0.03 s, kick 0.08 s, throw 0.2 s).
- **Moves on the move:** a strike can be thrown while walking or running. Mara steps forward during startup and active (jab 0.9, cross 1.2, kick 0.5, throw 0.4 m/s), then can drift 0.35 m/s while recovering.
- **Soft aim:** a strike started outside a fight turns her onto the nearest hittable man within 2.4 m and about 60° of where she is heading.
- **Fight footwork:** 1.4 m/s (0.6 m/s while blocking). She walks (backwards when retreating) above 0.6 m/s and keeps her guard otherwise.
- **Dodge:** a burst of 6 m/s that eases off to 0 over 0.36 s, in the direction she is steering (straight back with no direction). Works walking or fighting. Strikes that would land during the invulnerable window miss.
- **Telegraph:** before a hook he glows red (a red point light) and his **!** pulses for 0.75 s.
  - **Block the hook:** he is staggered and open for 1.25 s; hits on him do ×1.3 damage.
  - **Dodge the hook:** he is staggered and open for 0.7 s.
  - **Hit him during the wind-up:** counter hit, ×1.6 damage and ×1.5 knockback, his hook is cancelled, he is stunned for 0.8 s.
- **Interrupts:** a hit on him cancels his quick jab (only a counter stops the hook). A hit on Mara cancels her strike or dodge and stuns her for 0.22 s.
- **Hit feedback** (`feel.rs`, numbers in `FEEL`):
  - *Hitstop:* the whole game freezes for 0.05–0.08 s on a hit, scaled by damage (counter 0.08 s, block 0.05 s). Presses made during it stay in the buffer.
  - *Knockback:* the move's knockback is added to the target's `Mover::push` and decays at 9/s; a block still pushes Mara back 40%.
  - *Camera shake:* trauma 0.15 (block) to 0.6 (counter), offset ∝ trauma², decaying in real time.
  - *Flash:* a light and a spark on the front of the body that was hit, coloured by kind (hit, counter, on Mara, blocked, slipped), lasting 0.14 s of real time.
- **Courage:** starts at 100. Each hit costs `damage × 1.15 + reputation × 0.04`. When it reaches 0 he **runs**.
- **Health:** 100 each. He reaches 0 → **knockout**, and his body becomes an Avian ragdoll.
- **Mara goes down** at 0 HP. Sequence: fall (0.6 s), stay down (2.2 s), get up (1.4 s). She returns to Walking at 45% HP.
  - He **gloats** and stays marked. She can confront him again, or walk away; past 22 m he leaves.
- Mara regenerates 4 HP/s while walking.

### 1.5 Rewards

| Outcome | Reputation |
|---|---|
| Knockout | +15 |
| He runs | +10 |
| Talked down | +6 |
| Won without taking damage | +10 |
| Ignored / lost interest | 0 |

Rewards appear as popups and in the HUD feed. Reputation is saved after every change to
`$XDG_DATA_HOME/wollstonecraft/profile.ron` (default `~/.local/share/...`).

### 1.6 Session loop (one walk home)

- Start at the PlayerSpawn marker (−Z end of Kestrel Ave); home is the teal door of **1147 Kestrel**, 260 m away.
- 4 encounters at about 28 / 82 / 138 / 196 m (±6 m jitter). Each kind appears once in the first three; the fourth is random. Only one harasser is active at a time.
- Reaching the door (within 2.2 m) → **NightSummary**: handled, knockouts, ran, talked down, left alone, times down, reputation gained and total.
- **Enter** on the summary starts a new night: fresh crowd, new seed.

### 1.7 Long-term loop

- **Built:** reputation carries across walks and affects both backdown chance and how fast courage breaks.
- **Not built yet:** more districts; skill trees (Striking, Grappling, Conditioning, Street Smarts); recurring rival harassers; a gym and co-op.

### 1.8 Crowd

- **During a fight:** pedestrians within 24 m walk to a ring 4–6.5 m around the fighters, watch, and someone calls out every 1.8–3.2 s.
- **On a win:** cheer animation, a cheer sound and up to 3 lines.
- **When Mara goes down:** a worried line.
- Spectators disperse 4.5 s after the fight ends.

---

## 2. Architecture (Bevy 0.20)

### 2.1 States

`Loading → Intro → Walking ⇄ Fighting → Downed → Walking … → NightSummary → (Enter) Walking`

### 2.2 Tick order

Gameplay runs on a fixed **60 Hz tick** (`FixedUpdate`), so move timings and
the input buffer don't depend on frame rate. Every character and ragdoll
body has its `Transform` interpolated between ticks (Avian's
`PhysicsInterpolationPlugin::interpolate_all`), so motion renders smoothly at
any refresh rate. State changes apply at the end of the tick that asked for
them (`FixedLast`), so a slow frame that runs two ticks never sees a stale
state.

Keys are read every frame in `PreUpdate` (`input::read_input`): held
controls go to `Intent`, presses to `InputBuffer`.

Fixed tick (`states::GameSet`, chained in `FixedUpdate`):

1. `Input`: autoplay bot; `begin_night`
2. `Movement`: Mara's control, the downed sequence, kinematic move-and-slide for every `Mover`, reaching home, footsteps
3. `HarassTrigger`: encounter pacing
4. `NpcAi`: pedestrians, harasser state machine, status timers, billboarding the **!**
5. `CombatResolve`: attack timing, hit detection, blocks, counters, outcomes
6. `CrowdReact`
7. `Reputation`
8. then the input buffer ages (`FixedUpdate`, after `Reputation`)

Every frame (`Update`): hit feedback (`feel.rs`: hitstop, flashes), then `Camera` (follow + shake), then `Ui`.

`PostUpdate` work:
- The animation driver runs before `AnimationSystems`.
- The ragdoll bone driver runs after physics writeback and before transform propagation.
- Material swaps happen here too.

### 2.3 Components

| Component | Purpose |
|---|---|
| `Player`, `Npc { harasser }`, `Pedestrian`, `Harasser { kind, state, … }` | roles |
| `Marked(Timer)` | valid opponent + red **!** |
| `Health`, `Courage` | fight resources |
| `Attack { kind, t, resolved, contact }` | a move in progress; its phase and cancel windows come from `Move::spec()` |
| `Dodge { t, dir, slipped }` | Mara's dodge in progress |
| `Telegraph(Timer)` | wind-up window (counterable) |
| `Blocking`, `Stunned(Timer)`, `Knockdown(f32)` | fight status |
| `Mover { velocity, face, push }`, `BodyCollider` | kinematic movement; `push` is decaying knockback |
| `Anim`, `Skeleton` | animation driver and bone map |
| `Ragdoll`, `RagdollPart` | physics bodies after a knockout |

### 2.4 Messages

`Say`, `Popup`, `Sfx`, `RepEvent`, `FightOutcome`, `MakeRagdoll`, `Impact` (hit feedback).

### 2.5 Plugins and crates

| Need | Crate |
|---|---|
| Engine | `bevy 0.20.1` (built-in audio disabled) |
| Physics, collisions, move-and-slide, spatial queries, ragdolls | `avian3d 0.8` |
| Audio | `bevy_kira_audio 0.27` (wav) |
| Blender → Bevy components | `bevy_skein 0.7` (+ Skein Blender add-on 0.1.16) |
| Save file | `serde` + `ron` |

---

## 3. Asset pipeline

```
 Poly Haven (CC0) ──fetch_textures.py──► assets/textures/*.jpg ─┐
                                                                 ├─► build_street.py ──► kestrel_avenue.glb
 Blender + Skein components (wollstonecraft::*) ─────────────────────────────┘          + art/kestrel_avenue.blend
 MPFB (MakeHuman) ─► mixamo rig ─► clothes/eyes/hair cards ─► animlib clips ─► build_characters.py
                                                               ──► mara/man_*/woman_*.glb + art/*.blend
 gen_audio.py ──► assets/audio/*.wav (placeholders)
```

### 3.1 Characters (`tools/blender/build_characters.py`)

- **Body:** MPFB macro sliders, defined per character in `CHARACTERS`.
- **Rig:** MPFB's **mixamo** rig, so Mixamo, Rokoko and Move.ai clips retarget with no renaming.
- **Clothes:** body faces assigned by dominant bone to skin, top, pants or shoes. Each garment is smoothed (hides anatomy) and inflated.
- **Eyes:** spheres placed from MPFB's eye helpers.
- **Hair:** about 400 cards rooted on the scalp, draped around a head sphere, with bangs that stop above the brows.
- **Animations:** 18 clips authored in character space by `animlib.py`. These are stand-ins for mocap:
  - Idle, Walk, Run, FightIdle
  - Jab, Cross, Kick, Throw, Block, Hook, Dodge
  - Hit, Stagger, Fall, Down, GetUp
  - Taunt, Talk
- **Materials:** tagged `wollstonecraft::SkinSurface` / `wollstonecraft::HairSurface`.
- **QA:** `mise run preview` renders a 16-pose contact sheet.

### 3.2 Street (`tools/blender/build_street.py`)

- **Ground:** road, sidewalks, curbs, lane paint, zebra crossings.
- **Facades:** continuous rows of buildings with brick or plaster PBR and an emissive window atlas on a second UV set, plus shopfronts and neon signs.
- **Street furniture:** lamps, parked cars, bus shelters and bins.
- **1147 Kestrel:** a teal door with a brass plate and a porch light.

**Skein components:**

| Component | On | Effect in Bevy |
|---|---|---|
| `wollstonecraft::StaticCollider { shape }` | object | Avian static convex-hull colliders |
| `wollstonecraft::StreetLamp { intensity, range, warm }` | empty | Bevy spawns a spot light (point light if range < 10) |
| `wollstonecraft::HomeDoor { address }` | door | end of the walk |
| `wollstonecraft::PlayerSpawn { facing_deg }` | empty | start of the walk |
| `wollstonecraft::WetSurface { wetness, puddles }` | material | swapped for the wet-street WGSL material |

### 3.3 Replacing placeholder content

| Asset | Replace with | Keep |
|---|---|---|
| Characters | Character Creator 4 / MPFB / Human Generator → glTF | the Mixamo bone names and clip names (`anim::Clip::gltf_name`) |
| Animation | Mixamo / Rokoko / Move.ai on the mixamo rig, cleaned in Blender | the action names |
| Level | edit `art/kestrel_avenue.blend` in Blender with the Skein add-on, export glTF | the `wollstonecraft::*` components |
| Audio | real recordings | the filenames in `assets/audio` |

---

## 4. Rendering ("stylized-realistic", night rain)

- **Default (deferred):**
  - HDR, TonyMcMapface tonemapping, exposure EV100 6.2, bloom, distance fog
  - TAA
  - screen-space reflections: puddles reflect lamps, windows and neon
  - one shadow-casting moon light, plus 19 street lamps and neon emissives (boosted ×28 at load)
- **`--forward`:** MSAA ×4, hair uses alpha-to-coverage, no SSR.

### 4.1 Shaders (WESL, `assets/shaders/`)

- **wet_street.wesl** (deferred and forward):
  - wet darkening and lower roughness
  - fbm puddle mask that flattens normals to roughness 0.03
  - animated rain-ripple rings perturbing the normal
  - time comes from a material uniform, because the prepass layout has no view globals
- **skin.wesl** (forward only):
  - fake subsurface scattering: warm scatter at the light terminator and at grazing angles
  - cool rim light, scaled by local light
- **hair.wesl** (forward only):
  - two-lobe Kajiya-Kay highlights along the strand tangent, rebuilt from screen-space derivatives (the cards have no tangents)

**Rain:** 2,600 additive streaks recycled in a box around the camera.

---

## 5. Audio

| Sound | Use | Level |
|---|---|---|
| Rain | loop | −9 dB |
| City | loop | −20 dB |
| Crowd | loop, fades in during fights | −16 dB |
| Whistle, hit, swing, block, body fall, cheer, footsteps, door | one-shots | slight pitch variation |

---

## 6. Controls

| Action | Keys |
|---|---|
| Walk | WASD / arrows |
| Run | Shift |
| Confront | E |
| Jab (twice for jab → cross) | J / LMB |
| Kick | K / RMB |
| Throw (close range) | L / F |
| Block | Space (hold) |
| Dodge | C / Left Alt |
| Start / again | Enter |
| Screenshot | F12 |

**Command-line flags:**

| Flag | Effect |
|---|---|
| `--forward` | forward renderer with MSAA (see §4) |
| `--autoplay` | the bot plays the night |
| `--bot-passive` | the bot doesn't fight back (QA for the downed path) |
| `--bot-defend` | the bot only blocks and dodges (QA for defence) |
| `--shots DIR` | save a screenshot every 3 s and at key events (state changes, outcomes, the first 6 impacts) |
| `--exit-after SECS` | quit after this many seconds |
| `--seed N` | fixed random seed |
| `--physics-debug` | draw Avian collider gizmos |

---

## 7. POC acceptance criteria

Each item was verified with the autoplay bot and its screenshots (`mise run demo`).

- [x] The street loads from Blender glTF; Skein components turn into colliders, lights, spawn and door
- [x] All three custom WGSL materials replace the tagged glTF materials (wet ×4, skin ×6, hair ×3)
- [x] Encounters: all 3 kinds trigger, mark the man and talk; ignoring makes him lose interest
- [x] Confront → backs down (+6) / squares up → fight
- [x] Strike first → fight
- [x] Fight: combos, kick, throw (knockdown), telegraphed hook, block → open, counter hit
- [x] Input buffer, chain and defend cancels, hitstop, knockback, camera shake, impact flash
- [x] Dodge slips the hook (`--bot-defend`)
- [x] Outcomes: knockout → Avian ragdoll (+15), he runs (+10), untouched bonus (+10)
- [x] Mara goes down → he gloats, she gets up, re-confronts, fights again
- [x] Crowd gathers, calls out, cheers on a win and disperses
- [x] Reaching 1147 Kestrel → night summary; Enter → new night; reputation saved to disk
- [x] Both render paths run without GPU validation errors (deferred + SSR, forward + MSAA)

**Known limits of the POC:**

- Clothes are painted onto the body, not separate garments.
- The clips are hand-authored stand-ins.
- Ragdolls have no hands or feet.
- No navmesh: pedestrians walk in lanes.
- Sounds are synthesized placeholders.

---

## 8. Requirements

**Run:**
- Vulkan GPU. Tested on an AMD Radeon 8060S with RADV / Mesa 26.2.
- Linux with Wayland or X11, ALSA.

**Build:**
- Rust ≥ 1.97 (tested on 1.100).
- About 6 GB of disk for `target/`.
- The first build takes about 2–3 min on 32 cores.

**Assets:**
- Blender ≥ 5.0 (tested on 5.2.3 LTS) with the MPFB and Skein add-ons (`mise run setup:blender`).
- Python 3 (mise pins 3.13; `mise install` sets up Rust and Python).
- Network access for Poly Haven.
