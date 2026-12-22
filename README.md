# Desktop Companion

A small desk companion for the Raspberry Pi Pico W and a 128x64 display.

**Status:** the screen design and the PC watcher work. There is no firmware for
the Pico W yet, so for now the companion lives in the preview page.

![Waking up](images/wake-up.gif)

## The idea

The screen is the face. A sprout on top acts out the mood along with the eyes:
its leaves clap when it is happy, droop when it is sad, and fold into a bud
when it sleeps.

Open `index.html` in a browser to try every mood and screen, animated.

![Moods](images/moods.png)
![Screens](images/screens.png)

## It reacts to your PC

![Games](images/games.png)

On Windows, with Python installed, run:

```
python pc/watch.py
```

Then open http://127.0.0.1:8765. The companion dresses up while a game is open,
concentrates when you are in a code editor, and falls asleep after five minutes
without keyboard or mouse input. Add your own programs in `pc/rules.json`.

It also talks: Johnny's lines in Cyberpunk, a random splash text in Minecraft,
and "Okay", "Cool" and "Yeah" in GTA. It speaks shortly after a game starts and
then every 30 seconds. The lines are in `LINES` in `design/companion.js`.

The watcher looks at the names of open programs and window titles. It keeps
them on your PC: it only answers on 127.0.0.1, and only with the scene to show.

GTA 6 is recognised when it runs through VODKA. The launcher alone does not
count. GTA V and GTA IV use the same outfit.

### Wanted level, missions and deaths

![Missions and deaths](images/missions-and-deaths.png)

Two small mods tell the companion about your game while you play. They only
read, and change nothing. It shows your stars, announces a new mission, keeps
its name at the bottom right, and dies when you do.

In GTA 6 it also follows your Criminal Profile: calm and collected as a
Professional, and more violent at every step down to Irredeemable.

![Criminal profiles](images/criminal-profiles.png)

![Flatlined](images/death-cyberpunk.gif) ![Wasted](images/death-gta.gif)

| Game | Needs | Stars |
| --- | --- | --- |
| Cyberpunk 2077 | Cyber Engine Tweaks | 5 |
| GTA 6 | VODKA with VISE scripts | 6 |

```
python mods/install.py
```

Add `--remove` to take them out. Without the mods, only the outfits
and lines are shown. Cyber Engine Tweaks must support your game version: after a
game update, update it too.

## Design rules

- 128x64, 1 bit per pixel. No greys: the blush is a checkerboard.
- Rows 0-15 hold the sprout, labels and accents. Rows 16-63 hold the face or
  content. Only the Minecraft helmet crosses the line, so two-tone yellow/blue panels
  work too.
- At most 30% of the pixels are lit, to go easy on an OLED.
- Moods change through a blink: shut on the old face, open on the new one.
- On information screens the face shrinks to the left and keeps reacting.

The time, weather and message in the pictures are sample data.

## Files

| Path | What it is |
| --- | --- |
| `design/companion.js` | The design itself. Everything else is generated from it. |
| `design/preview.html` | Template for the preview page |
| `index.html`, `images/` | Generated. Rebuild with `node tools/build.js` |
| `pc/watch.py`, `pc/rules.json` | Works out what you are doing on the PC |
| `mods/` | The game mods and their installer |
| `tools/check.js` | Checks the rules above. Run `node tools/check.js` |

Building the images needs Python with Pillow.
