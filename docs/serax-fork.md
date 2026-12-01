# The serax fork of foxhound

Branch `foxhound-serax`: [readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound) `main` at `297f58ae`
(2026-12-01) plus the commits below. Tested on one PC only: i7-10700K (8 cores / 16 threads), RTX 3080 10 GB,
32 GB RAM, Windows 11, 2560x1440 screen. As upstream: no game files, code or assets are here
([asset-policy.md](asset-policy.md)); you need your own copy of the title.

Every figure below is from this PC's play logs. One session per figure unless said: the scene is not reproducible,
so treat differences under 15 % as noise.

## What this fork adds

Own commits:

| Commit | What | Why / evidence |
|---|---|---|
| `59f78a35` | mimalloc pinned to 0.1.52 (offline build); `victory warm` no longer marks pipelines interrupted by Ctrl+C (`0xc000013a`) as bad | interrupted warm-ups left pipelines never made again |
| `4c3bc039` | the asking thread's priority (`VICTORY_ASK_PRIORITY`, after VIctory 78ae3845) | A/B in one session: neutral here |
| `3f524065` | slots whose texture waits for room show the neutral stand-in, not a null view (`VICTORY_NEUTRAL_STAND_IN=0`: as before) | green cars, black patches while the card was full |
| `dcc8429a` | the XMA decoder thread runs above the helpers and joins MMCSS "Pro Audio" (`VICTORY_XMA_PRIORITY`) | sound crackled when frames dropped |
| `2a0e24a0` | port of tikD1337 `5b6d24c7` (as in trustno1-coder/VIctory-NVIDIA main): copies of textures the title streamed out go first; their slots show the neutral texture and are served first when the memory comes back (`VICTORY_SWEEP_UNMAPPED=0`, `VICTORY_GONE_NEUTRAL=0`: as before) | texture queue at "no room, new textures wait" |
| `d03358df` | ...but only while the card is near the texture queue's line | with room on the card, cars and people streamed out and back in flickered (slots shown after their upload +43 %) |
| `adcec1a6` | the numbers' panel in every build, not only diagnostics ones: F3, or `VICTORY_PANEL=1` to start with it (as Slaktarn700/SlaktarnVI `9a713d2e`) | frame rate, RAM and video memory on the picture, also in full screen |
| `6543b77f` | FSR 3 frame generation is given, for what stands still, the depth of a frame ago where that was farther (`VICTORY_FG_DEPTH_BEFORE=0`: the title's depth as it is); port of Slaktarn700/SlaktarnVI `framegen/depth.rs` and `camera.rs` (the title's camera from its velocity pass) to this tree's `streamline/fsr.rs` | the followed car's rear was painted on the road in generated frames at 15 to 20 real frames a second. One session: 155 of 156 presents given it, the camera found for every one; driving, 47 % of the points sampled stand still and 45 % were moved back; standing, none. The picture itself: judged by eye only |

Cherry-picks, authors kept: `9f72b8e6` Zettrox's controller-hold patch for the Z-ROX trainer's menu (below), adapted;
`13a55f3d` BC7 dictionary fix, `92926252` wave64 folding (`VICTORY_WAVE_FOLDED=1`),
`a1aafb3d` exact folded form first (`VICTORY_FOLD_APPROXIMATE=1`) from Nixitov/Riptide; `564219ae` XDAT FSSM records;
`61fdff92`, `b0d9c8ab`, `216c1823`, `180968d4`, `2ee54e67` submission work by Grein; `2235b646` empty-EXEC guards;
`ff2d9306` drop reasons and the card's memory by holder in release logs; `5148794e` reflections stand-in (white
eyes); `f78d7ece` `v_fmac` abs/neg bits. `e1efe48d` was taken and reverted (`2c51fffe`): it needs a later change
this tree does not have.

## Settings used on the RTX 3080 (launcher.ini)

`resolution=1440` (Series X profile), `dlss=balanced`, `fps=title`, `priority=above`, `vram=auto`,
`display=windowed` (the window's title then carries the layer's counter: `| VIctory <n> fps <ms> ms/frame`),
and these extra switches:

```
VICTORY_PANEL=1
VICTORY_DLSS_PRESET=K
VICTORY_POOL_PACK=1
VICTORY_STORE_BESIDE=0
VICTORY_GUARD_HOT=0
VICTORY_WAVE_FOLDED=1
VICTORY_FOLD_APPROXIMATE=1
VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298,51e19585b4753814,aaabcd7a8ec90db8,9f3ecb8d133084bf,2a00e6082220d9a5
```

- `VICTORY_LEAVE_OUT`: the launcher's two (decal defragmentation, heat haze) plus the title's motion-blur downsample
  (4 variants): at 10-20 fps the blur of one frame's movement doubled cars and smeared the road.
- `VICTORY_POOL_PACK=1`: texture pieces from the fullest block (VIctory-NVIDIA's default as `fullest_first`). Free
  space inside texture blocks: 444-588 MB without, 191 MB with (the second figure from a Series S session: not a
  like-for-like comparison).
- `resolution=1080` (Series S) gives a 1080p picture stretched to a 1440p screen: blurry, coarser shadows.

## Measured on this PC

- Rendered frames in town traffic, Series X 1440p, DLSS balanced: 15-18 fps at 5,500-6,400 draws a frame.
- The limit is the layer's submitting thread, not the card: about 65 ms of work a frame (write watch 8, the lists'
  steps 20, planning the steps done on the card 10-11, copies in the card's memory 6-8, waits for flights 6-15);
  the process holds about 12 of 16 logical processors and 24 GB of RAM.
- Grein's three submission changes (`180968d4`, `2ee54e67`, and `4c3bc039` here), switched every 20 s in one
  session (`VICTORY_ASK_PRIORITY=ab`, `VICTORY_GUARD_FIRST=ab`, `VICTORY_GUARD_REST_AB=3000:500`): 18.2 fps on,
  18.3 fps off, 35 one-second lines each. Neutral here.
- FSR 3 frame generation at this base rate: rendered fps equal (17.8 with, 17.7 without); its buffers take about
  390 MB of the card from the textures (texture queue full in 42 % of readings with it, 12 % without) and the bottom
  of the screen judders when moving. A choice, not a gain in rendering.
- Windowed against borderless full screen: no difference in rendered fps.

## Not fixed here

Upstream's known issues stand (its README): no ray tracing at a playable rate, the two shadow programs that do not
translate (`a1bf269d5b19f025`, `b8f3f7979d6bbc50`), dark screens in the world, the water's surface. VIctory-NVIDIA's
render-target aliasing (`VICTORY_ALIAS_TARGETS`) was not taken: it is off there for block artifacts.

Slaktarn700/SlaktarnVI's keyboard and mouse play with its F1 settings menu is not here. The pad's pictures on the
screen are the title's own (Xbox ones, also with a DualSense).

## The Z-ROX trainer's menu (not in this repository)

Z-ROX is a trainer for title 1.0.2.1 by Zettrox (GPL-3.0): its `Z-ROX.exe` writes the
trainer into the running game's memory; the menu opens with F4, or RB + D-pad left. `9f72b8e6` is its patch for this
layer: while the menu is open its buttons (D-pad, A, B, LB, RB) are held back from the title. On this PC it is built
from its sources and started some 30 s after the game's window is there; one session: `Z-ROX is in the game`, then
`pad: the host shares the controller with the menu` in the play log. It wants a `mods` folder beside the game for
what it saves.

## Tools

- `scripts/mesure-session.ps1 [log names]`: a play log's gameplay frame-rate lines, texture queue, free space in
  texture blocks, the card's memory by holder, host memory pressure.
- `scripts/ab-mesure.ps1 [log]`: the frame-rate lines of a session run with the `ab` switches above, by phase.

Build as upstream: `scripts\build-launcher.ps1 -Package`.
