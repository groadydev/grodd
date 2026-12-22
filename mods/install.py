"""Copies the companion mods into the games. Close the games first.

    python mods/install.py            install both
    python mods/install.py --remove   take them out again

Only this project's own files are written or deleted. If a game is somewhere
else, set the folder with CYBERPUNK_DIR or VODKA_DIR.
"""
import os
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CYBERPUNK = Path(os.environ.get("CYBERPUNK_DIR", r"C:\Program Files (x86)\Steam\steamapps\common\Cyberpunk 2077"))
VODKA = Path(os.environ.get("VODKA_DIR", Path(os.environ.get("LOCALAPPDATA", "")) / "VODKA"))

MODS = [
    # name, file here, folder that must exist, where the file goes
    ("Cyberpunk 2077", HERE / "cyberpunk/companion_wanted/init.lua",
     CYBERPUNK / "bin/x64/plugins/cyber_engine_tweaks", "mods/companion_wanted/init.lua", "Cyber Engine Tweaks"),
    ("GTA 6", HERE / "gta6/companion_wanted.luau", VODKA / "scripts", "companion_wanted.luau", "VODKA with VISE"),
]


def main(remove):
    for name, source, base, place, needs in MODS:
        target = base / place
        if remove:
            target.unlink(missing_ok=True)
            own = target.parent
            if own.name == "companion_wanted" and own.is_dir():
                for made in ("state.txt", "wanted.txt"):
                    (own / made).unlink(missing_ok=True)
                if not any(p.name != "db.sqlite3" and p.suffix != ".log" for p in own.iterdir()):
                    shutil.rmtree(own)  # only files Cyber Engine Tweaks made for this mod
            print(f"{name}: removed")
        elif not base.is_dir():
            print(f"{name}: skipped, {needs} not found in {base}")
        else:
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            print(f"{name}: installed {target}")


if __name__ == "__main__":
    main("--remove" in sys.argv)
