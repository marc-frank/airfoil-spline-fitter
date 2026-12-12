# The README's media

The pictures in this folder are made by the window itself, driven
headlessly by the ignored test `readme_media`
(`crates/spline-airfoil-designer-gui/src/ui_tests.rs`): 1500 x 950, motion off, the
neutral temperature, fixed panel sizes. Each shown run is then normalized
and aligned to its curve, as the report offers for these cambered sections
(their curve's nose is not quite on (0, 0)), so the pictures end on a run
that asks nothing more of the user.

| File | What it shows |
|---|---|
| `icon.png` | Tightly cropped transparent copy of `crates/spline-airfoil-designer-gui/assets/app_icon.png` (`512 x 277`, no vertical padding) for the README header |
| `fit-light.png`, `fit-dark.png` | NACA 2412, 81 points a side, after a tolerance search of 1e-5 (the default settings otherwise; the airfoil's own 1e-6 is missed by a little at 2 x 44 control points): the curve, the curvature comb, the deviation trace and the report's verdict |
| `leading-edge-light.png`, `leading-edge-dark.png` | The same run zoomed to the nose, the report's junctions open |
| `compare-dark.png`, `compare-light.png` | NACA 0012, 4415 and 2412, each fitted over a sweep of control points, the log in Chart view, 2412's fit of 2 x 12 shown |
| `video/` (not committed) | The frames of the fit video: the same search with Live preview (Detailed), a frame every 40 ms of the fit as the window shows it, the report column folded while it runs (its clock would count the time spent saving frames), then the result |

## Making them again

From the repository's root (Git Bash):

```bash
SPLINE_AIRFOIL_DESIGNER_SHOTS=docs/media cargo test --release -p spline-airfoil-designer-gui -- --ignored readme_media --nocapture
```

The test prints how long the search took and how many frames it wrote.
Then shrink the pictures, losslessly (ImageMagick):

```bash
for f in docs/media/*.png; do magick "$f" -strip -define png:compression-level=9 "$f"; done
```

## The video

The frames become an H.264 MP4 of 30 frames a second: a second on the
loaded airfoil, the fit stretched to 14 seconds, then two seconds held on
the result (17 seconds, about 1.5 MB):

```bash
N=$(ls docs/media/video/*.png | wc -l)
ffmpeg -y -framerate $N/14 -i docs/media/video/%04d.png \
  -vf "tpad=start_mode=clone:start_duration=1:stop_mode=clone:stop_duration=2,fps=30,format=yuv420p" \
  -c:v libx264 -preset slow -crf 20 -movflags +faststart docs/media/fit.mp4
```

`fit.mp4` and `video/` stay out of git (`.gitignore`): the video is uploaded
through GitHub's README editor, which gives the URL the README plays it
from.
