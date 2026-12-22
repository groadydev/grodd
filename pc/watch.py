"""Works out what you are doing on this PC and picks a scene for the companion.

Run it, then open http://127.0.0.1:8765. Windows only, no packages needed.
    python pc/watch.py          serve the live preview
    python pc/watch.py --once   print the current scene and exit
"""
import ctypes
import json
import re
import sys
import unicodedata
from ctypes import wintypes
from fnmatch import fnmatch
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PORT = 8765


def pick(rules, front, windows, idle_seconds):
    """Choose (scene, reason, the mod's file or None).

    Windows are (exe, title, folder) tuples; front may be None.

    An open game wins even when it is not in front, so checking a wiki on
    another monitor, or playing with a controller, does not take the outfit off.
    """
    def match(rule, window):
        exe, title = window[0].lower(), window[1].lower()
        return any(fnmatch(exe, e.lower()) for e in rule["exe"]) and (
            "title" not in rule or any(t.lower() in title for t in rule["title"]))

    for window in ([front] if front else []) + windows:
        for rule in rules["games"]:
            if match(rule, window):
                source = Path(window[2]) / rule["mod"] if "mod" in rule else None
                return rule["scene"], f"Playing {rule['name']}", source
    if idle_seconds >= rules["idle_minutes"] * 60:
        return "asleep", "You are away", None
    for rule in rules["apps"]:
        if front and match(rule, front):
            return rule["scene"], f"Using {rule['name']}", None
    return "calm", "Nothing special open", None


NOTHING = {"wanted": None, "dead": False, "mission": None, "profile": None}


def plain(text):
    """The display's font is ASCII, so fold accents and curly quotes."""
    text = text.translate({0x2018: "'", 0x2019: "'", 0x201C: '"', 0x201D: '"', 0x2013: "-", 0x2014: "-", 0x2026: "..."})
    text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode()
    return " ".join(text.split())


def read_state(path):
    """What a mod last reported, in the shape of NOTHING. See the mods folder."""
    try:
        with open(path, "rb") as file:
            file.seek(0, 2)
            file.seek(max(0, file.tell() - 256 * 1024))  # a log can be long
            text = file.read().decode("utf-8", "replace")
    except OSError:
        return NOTHING
    if Path(path).suffix == ".log":
        found = re.findall(r"companion_wanted=(\d)(?: dead=(\d)(?: profile=([0-4-]))? mission=([^\r\n]*))?", text)
        level, dead, profile, mission = found[-1] if found else ("", "", "", "")
    else:
        fields = dict(line.split("=", 1) for line in text.splitlines() if "=" in line)
        level, dead, profile, mission = (fields.get(k, "") for k in ("wanted", "dead", "profile", "mission"))
    if not level.isdigit():
        return NOTHING
    return {"wanted": int(level), "dead": dead == "1", "mission": plain(mission) or None,
            "profile": int(profile) if profile.isdigit() else None}


if sys.platform == "win32":
    user32 = ctypes.WinDLL("user32")
    kernel32 = ctypes.WinDLL("kernel32")
    ENUM = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user32.EnumWindows.argtypes = [ENUM, wintypes.LPARAM]
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.QueryFullProcessImageNameW.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
    kernel32.GetTickCount.restype = wintypes.DWORD


class LastInput(ctypes.Structure):
    _fields_ = [("size", wintypes.UINT), ("time", wintypes.DWORD)]


def describe(hwnd):
    """(exe name, title, folder) of a window, or None if Windows will not say."""
    pid = wintypes.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    handle = kernel32.OpenProcess(0x1000, False, pid.value)  # query limited information
    if not handle:
        return None
    try:
        path, size = ctypes.create_unicode_buffer(1024), wintypes.DWORD(1024)
        if not kernel32.QueryFullProcessImageNameW(handle, 0, path, ctypes.byref(size)):
            return None
    finally:
        kernel32.CloseHandle(handle)
    title = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(hwnd, title, 512)
    folder, exe = path.value.rsplit("\\", 1)
    return exe, title.value, folder


def look():
    """The front window, all visible windows, and seconds since last input."""
    handles = []

    @ENUM
    def collect(hwnd, _):
        if user32.IsWindowVisible(hwnd):
            handles.append(hwnd)
        return True

    user32.EnumWindows(collect, 0)
    front = user32.GetForegroundWindow()
    last = LastInput(ctypes.sizeof(LastInput), 0)
    user32.GetLastInputInfo(ctypes.byref(last))
    idle = ((kernel32.GetTickCount() - last.time) & 0xFFFFFFFF) / 1000
    return describe(front) if front else None, [w for w in map(describe, handles) if w], idle


def current():
    rules = json.loads((ROOT / "pc" / "rules.json").read_text(encoding="utf-8"))
    scene, reason, source = pick(rules, *look())
    return {"scene": scene, "reason": reason, **(read_state(source) if source else NOTHING)}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        # Refuse other host names, so no website can read this through the browser.
        if self.headers.get("Host") not in (f"127.0.0.1:{PORT}", f"localhost:{PORT}"):
            return self.send_error(403)
        if self.path == "/":
            body, kind = (ROOT / "index.html").read_bytes(), "text/html; charset=utf-8"
        elif self.path == "/activity":
            body, kind = json.dumps(current()).encode(), "application/json"
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    if sys.platform != "win32":
        sys.exit("The watcher only works on Windows.")
    if "--once" in sys.argv:
        print(json.dumps(current()))
    else:
        print(f"Open http://127.0.0.1:{PORT}  (Ctrl+C stops)", flush=True)
        try:
            ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
        except KeyboardInterrupt:
            pass
