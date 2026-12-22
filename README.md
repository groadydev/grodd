# Desktop Companion

A small desk companion for the Raspberry Pi Pico W and a 128x64 display.

**Status: screen design, waiting for approval.** There is no firmware yet.

![Waking up](images/wake-up.gif)

## The idea

The screen is the face. A sprout on top acts out the mood along with the eyes:
its leaves clap when it is happy, droop when it is sad, and fold into a bud
when it sleeps.

Open `index.html` in a browser to try every mood and screen, animated.

![Moods](images/moods.png)
![Screens](images/screens.png)

## Design rules

- 128x64, 1 bit per pixel. No greys: the blush is a checkerboard.
- Rows 0-15 hold the sprout, labels and accents. Rows 16-63 hold the face or
  content. Nothing crosses the line, so two-tone yellow/blue panels work too.
- At most 25% of the pixels are lit, to go easy on an OLED.
- Moods change through a blink: shut on the old face, open on the new one.
- On information screens the face shrinks to the left and keeps reacting.

The time, weather and message in the pictures are sample data.

## Files

| Path | What it is |
| --- | --- |
| `design/companion.js` | The design itself. Everything else is generated from it. |
| `design/preview.html` | Template for the preview page |
| `index.html`, `images/` | Generated. Rebuild with `node tools/build.js` |
| `tools/check.js` | Checks the rules above. Run `node tools/check.js` |

Building the images needs Python with Pillow.
