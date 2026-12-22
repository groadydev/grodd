"""Checks which scene the watcher picks. Run: python tools/test_watch.py"""
import json, pathlib, sys, tempfile
root = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(root / "pc"))
from watch import NOTHING, pick, read_state

rules = json.loads((root / "pc" / "rules.json").read_text(encoding="utf-8"))
web = ("chrome.exe", "Minecraft Wiki - Google Chrome")
java = ("javaw.exe", "Minecraft 1.21.4 - Singleplayer")
cases = [
    ("Minecraft Java", java, [], 0, "minecraft"),
    ("Minecraft Bedrock", ("Minecraft.Windows.exe", "Minecraft"), [], 0, "minecraft"),
    ("another Java program", ("javaw.exe", "Tax tool"), [], 0, "calm"),
    ("reading the wiki only", web, [web], 0, "calm"),
    ("reading the wiki mid-game", web, [web, java], 0, "minecraft"),
    ("controller play, no input", ("Cyberpunk2077.exe", "Cyberpunk 2077"), [], 9999, "cyberpunk"),
    ("GTA V", ("GTA5.exe", "Grand Theft Auto V"), [], 0, "gta"),
    ("GTA V Enhanced", ("gta5_enhanced.exe", ""), [], 0, "gta"),
    ("GTA 6 through VODKA", ("vodka.exe", ""), [], 0, "gta"),
    ("only the VODKA launcher", ("vodka-launcher.exe", "VODKA"), [], 0, "calm"),
    ("GTA 6 trailer in a browser", ("firefox.exe", "Grand Theft Auto VI Trailer"), [], 0, "calm"),
    ("two games, the front one wins", ("GTA5.exe", ""), [java], 0, "gta"),
    ("coding", ("Code.exe", "main.py"), [], 0, "focused"),
    ("away from an editor", ("Code.exe", "main.py"), [], 300, "asleep"),
    ("lock screen", None, [], 0, "calm"),
]
place = lambda w: w and (*w, "C:/game")
cases = [(n, place(f), [place(x) for x in w], i, want) for n, f, w, i, want in cases]
bad = [(n, got, want) for n, f, w, i, want in cases if (got := pick(rules, f, w, i)[0]) != want]
def state(name, text):
    with tempfile.TemporaryDirectory() as d:
        p = pathlib.Path(d) / name
        p.write_text(text, encoding="utf-8")
        return tuple(read_state(p).values())
say = "[INFO] companion_wanted=%d dead=%d mission=%s\n"
none = tuple(NOTHING.values())
states = [
    ("file", state("state.txt", "wanted=4\ndead=0\nmission=The Rescue\n"), (4, False, "The Rescue", None)),
    ("dead, no mission", state("state.txt", "wanted=0\ndead=1\nmission=\n"), (0, True, None, None)),
    ("file caught empty", state("state.txt", ""), none),
    ("accents and quotes", state("state.txt", "wanted=0\ndead=0\nmission=Pok\u00e9 \u2019n\u2019 = Roll\n"), (0, False, "Poke 'n' = Roll", None)),
    ("log, last one wins", state("vise.log", say % (2, 0, "A") + "[INFO] radio\n" + say % (5, 1, "B c") + "[WARN] phone\n"), (5, True, "B c", None)),
    ("log, no mission", state("vise.log", say % (1, 0, "") + "[INFO] radio\n"), (1, False, None, None)),
    ("log from the first mod version", state("vise.log", "[INFO] companion_wanted=3\n"), (3, False, None, None)),
    ("log with a profile", state("vise.log", "[INFO] companion_wanted=2 dead=0 profile=3 mission=A b\n"), (2, False, "A b", 3)),
    ("log, profile unknown", state("vise.log", "[INFO] companion_wanted=2 dead=0 profile=- mission=\n"), (2, False, None, None)),
    ("log without the mod", state("vise.log", "[INFO] radio\n"), none),
    ("very long log", state("vise.log", say % (1, 0, "") + "x" * 80 * 9000 + "\n" + say % (3, 0, "")), (3, False, None, None)),
    ("no file", tuple(read_state("nowhere/state.txt").values()), none),
    ("only games with a mod have a file", pick(rules, place(java), [], 0)[2], None),
]
bad += [l for l in states if l[1] != l[2]]
print(*(f"FAIL {b}" for b in bad), sep="\n") if bad else print(f"OK: {len(cases) + len(states)} cases")
sys.exit(bool(bad))
