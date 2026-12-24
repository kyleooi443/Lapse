# The Lapse film

The source of `landing/lapse.mp4`. It is an HTML page that HyperFrames 0.10.15 turns into a video.

| File | What it does |
|---|---|
| `film.tpl` | The look and the timing |
| `make.py` | Fills in the files, the popup and the sounds, and writes `index.html` |
| `music.mjs` | Makes the music, `assets/music.wav` |
| `hf.sh` | Runs HyperFrames through its Claude skill |
| `mix.sh` | Joins the picture, the sounds and the music |

These files are not in the repository. Add them before you build:

- `assets/fonts/dots.ttf`: copy `landing/dots.ttf`.
- `assets/gsap.min.js`: GSAP 3, from https://gsap.com.
- `assets/sfx`: the sounds that come with HyperFrames. They are from Pixabay, under the
  [Pixabay Content License](https://pixabay.com/service/license-summary/), which does not allow
  sharing them as separate files.

Then build, from this folder:

```bash
python3 make.py && node music.mjs && ./hf.sh render -o lapse-raw.mp4 --fps 30 && sh mix.sh ../../landing/lapse.mp4
```
