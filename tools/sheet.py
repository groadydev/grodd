"""Turn raw 1-bit frames (from build.js) into PNGs. Usage: sheet.py frames.json out_dir"""
import json, sys, pathlib
from PIL import Image, ImageDraw

INK, OFF, GAP = (232, 244, 255), (6, 8, 12), (30, 34, 42)

def frame(bits, scale):
    im = Image.new("RGB", (128, 64), OFF)
    im.putdata([INK if b == "1" else OFF for b in bits])
    return im.resize((128 * scale, 64 * scale), Image.NEAREST)

def sheet(items, cols, scale, pad=14, cap=22):
    rows = -(-len(items) // cols)
    cw, ch = 128 * scale + pad, 64 * scale + cap + pad
    im = Image.new("RGB", (cols * cw + pad, rows * ch + pad), GAP)
    d = ImageDraw.Draw(im)
    for n, (name, bits) in enumerate(items):
        x, y = pad + n % cols * cw, pad + n // cols * ch
        im.paste(frame(bits, scale), (x, y))
        d.text((x + 2, y + 64 * scale + 5), name, fill=(190, 198, 210), font_size=14)
    return im

data = json.loads(pathlib.Path(sys.argv[1]).read_text())
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True, parents=True)
for s in data["sheets"]:
    sheet(s["items"], s["cols"], s["scale"]).save(out / f"{s['name']}.png")
for a in data.get("gifs", []):
    ims = [frame(b, 4) for b in a["frames"]]
    ims[0].save(out / f"{a['name']}.gif", save_all=True, append_images=ims[1:], duration=a["ms"], loop=0)
