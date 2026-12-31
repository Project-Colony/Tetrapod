# The ship and its world

The pictures in `crates/tetrapod-scene/assets` are rendered from the files here. They are the form one edits, so
they ship under the same licence as the program, GPL-3.0-or-later.

| File | What it is |
|---|---|
| `blender/tetrapod_colony_v2.blend` | the ship, landed with its ramp shut. `blender/ship.py` builds it again from `hull.py`, `parts.py`, `kit.py` and `mats.py` |
| `blender/place.py` | the world: the basalt terrace, the tidal flat, the far rocks, the sky in two lights, the steam and the dust |
| `blender/monde.py` | everything that moves: the ramp, the engines, the take-off, the flight, the visitor that lands |
| `blender/jet.py`, `post.py` | the jets as glowing gas; the development of each render into a picture |
| `blender/pc.py` | the cameras of the desktop window, the drop ring, the crates, the cards on the ramp |
| `blender/layers.py` | renders one window as layers: the ground, the ship, the steam, the lamps |
| `cut.py` | cuts the renders into WebP pictures and writes `places.json` |
| `render.sh` | every render of one light, one after the other |

## Rendering

You need Blender 5.3 with Cycles on an NVIDIA graphics card (the scripts ask for OptiX). `cut.py` needs Python 3
with NumPy and Pillow.

```bash
cd art
BLENDER=/path/to/blender ./render.sh soir
BLENDER=/path/to/blender ./render.sh aube
BLENDER=/path/to/blender ./render.sh shared
python3 cut.py blender/out ../crates/tetrapod-scene/assets
```

`soir` is the evening of the dark themes, `aube` the morning of the light themes (its pictures go to
`assets/matin`), `shared` the jets and the dust. The renders land in `blender/out`, which git ignores. On an
RTX 5080 one light takes 10 to 14 minutes, the shared pictures 2 more.

`cut.py` also puts the layers of the home back together from the WebP files and prints how far they are from the
whole render. Run `cargo test -p tetrapod-scene` afterwards: it checks the weight of the pictures, the memory each
scene takes and where the ship lands in a window.

`pc.py` alone renders the pictures of the window as they were approved, with the drop ring and the cards on the ramp.
For the ramp it wants five pictures of your own, `blender/img/a.png` to `e.png`, in portrait at 3:4.
