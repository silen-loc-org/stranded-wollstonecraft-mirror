# Wollstonecraft (POC)

Mara walks home along a rainy street at night. Some men won't leave her
alone. You choose: walk on, confront them, or fight. Bevy 0.20, Avian
physics, Kira audio, with a Blender/MPFB asset pipeline and Skein components.

The full design, numbers and pipeline are in **[docs/SPEC.md](docs/SPEC.md)**.

## Quick start

You need [mise](https://mise.jdx.dev), a Vulkan GPU, and on Linux the usual
Bevy system packages (`alsa-lib`, `systemd-libs`/libudev, `wayland`,
`libxkbcommon`). Generated assets are committed, so Blender isn't needed to
play.

```sh
git clone https://twig.silenlocatelli.ch/stranded/wollstonecraft.git
cd wollstonecraft
mise install        # Rust 1.100 + Python 3.13
mise run play       # build (release) and play; first build ~3-5 min
```

Other tasks (`mise tasks` lists them all):

```sh
mise run demo           # the bot plays a whole night; screenshots in ./screenshots
mise run play:forward   # forward renderer: MSAA + alpha-to-coverage hair, no SSR
mise run dev            # fast-iteration debug build (dynamic linking)
mise run check          # fmt + clippy + build

# Regenerating assets (needs Blender 5.x on PATH, or BLENDER=/path/to/blender)
mise run setup:blender  # installs the MPFB + Skein add-ons into Blender
mise run assets         # Poly Haven textures, audio, characters, street (~30 s)
mise run preview        # Mara's animation contact sheet
```

## Controls

| Action | Keys |
|---|---|
| Walk / run | WASD, Shift |
| Confront | E |
| Jab (twice for a cross) | J / LMB |
| Kick | K / RMB |
| Throw (close range) | L / F |
| Block | hold Space |
| Dodge | C / Left Alt |
| Start / walk again | Enter |
| Screenshot | F12 |

A red glow means a big hook is coming. Block it or dodge it to leave him
open, or hit him during the wind-up for a counter hit.

Presses are buffered for 0.15 s, so you can press the next strike a little
early: it comes out as soon as the current one allows. Every move's timing
(startup, active, recovery, cancel windows) is in one table in
`src/components.rs`.

![A fight on Kestrel Avenue](docs/media/fight.png)

## Layout

```
src/                 Bevy game (one plugin per module; see docs/SPEC.md §2)
assets/shaders/      wet_street / skin / hair  (WESL)
assets/models/       generated glTF  (mise run assets:characters / assets:street)
assets/textures/     Poly Haven CC0 + generated window atlas and hair strands
assets/audio/        generated placeholder sounds
art/*.blend          editable Blender sources written by the build scripts
tools/blender/       build_characters.py, build_street.py, animlib.py, preview_poses.py
tools/               fetch_textures.py, gen_audio.py
```

## Editing in Blender

Open `art/kestrel_avenue.blend`. Select an object (or a material), then use
the Skein panel to add or edit `wollstonecraft::*` components. Export to
`assets/models/kestrel_avenue.glb` with "Include > Custom Properties"
enabled.

To get component pickers in Blender, run `cargo run --features blender-link`
and click "Fetch Bevy registry" in the Skein panel.

## Flags

| Flag | Effect |
|---|---|
| `--forward` | forward renderer with MSAA ×4 and alpha-to-coverage hair (no SSR) |
| `--autoplay` | the bot plays the night |
| `--bot-passive` | the bot doesn't fight back (QA for the downed path) |
| `--bot-defend` | the bot only blocks and dodges (QA for defence) |
| `--shots DIR` | screenshot every 3 s and at key events |
| `--exit-after S` | quit after S seconds |
| `--seed N` | fixed random seed |
| `--physics-debug` | draw Avian collider gizmos |
