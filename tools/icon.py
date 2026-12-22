"""Makes images/icon.png and icon.ico from a frame: node tools/build.js runs it."""
import json, sys
from PIL import Image, ImageDraw
from pathlib import Path

bits = json.loads(Path(sys.argv[1]).read_text())["icon"]
out, S = Path(sys.argv[2]), 1024
face = Image.new("L", (80, 80))
for i, b in enumerate(bits):
    x, y = i % 128 - 24, i // 128 + 8
    if b == "1" and 0 <= x < 80: face.putpixel((x, y), 255)
face = face.resize((720, 720), Image.NEAREST)
ground = Image.new("RGB", (1, 256))
for y in range(256): ground.putpixel((0, y), tuple(round(a + (b - a) * y / 255) for a, b in zip((58, 64, 82), (14, 16, 24))))
ground = ground.resize((S, S))
ground.paste((236, 246, 255), (152, 140), face)
shape = Image.new("L", (S, S))
n, r = 5, 432                          # a rounded square without corners that start abruptly
ImageDraw.Draw(shape).polygon([(512 + r * (1 if c >= 0 else -1) * abs(c) ** (2 / n), 512 + r * (1 if s >= 0 else -1) * abs(s) ** (2 / n))
                               for a in range(1440) for c, s in [(__import__("math").cos(a * 3.14159265 / 720), __import__("math").sin(a * 3.14159265 / 720))]], fill=255)
icon = ground.convert("RGBA")
icon.putalpha(shape)
icon = icon.crop((72, 72, 952, 952)).resize((512, 512), Image.LANCZOS)
icon.resize((256, 256), Image.LANCZOS).save(out / "icon.png")
icon.save(out / "icon.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
