#!/bin/sh
# Tries the real thing on Linux without a screen or speakers: sound, the song that is on,
# notifications and the window. For GitHub's machines, but it runs anywhere with
# pulseaudio, dbus, python3-dbus, python3-gi, xvfb, openbox, imagemagick and xterm.
#
#     dbus-run-session -- sh tools/linux-test.sh <folder for the pictures>
set -eu
here=$(cd "$(dirname "$0")/.." && pwd); out=$1; mkdir -p "$out"; out=$(cd "$out" && pwd)
XDG_RUNTIME_DIR=$(mktemp -d); export XDG_RUNTIME_DIR; chmod 700 "$XDG_RUNTIME_DIR"
pulseaudio --daemonize=yes --exit-idle-time=-1 -n -L 'module-native-protocol-unix' -L 'module-null-sink sink_name=test'
sleep 1

# A click twice a second, for a minute.
python3 - "$out/click.wav" <<'P'
import math, struct, sys, wave
w = wave.open(sys.argv[1], 'wb'); w.setparams((1, 2, 44100, 0, 'NONE', None))
one = b''.join(struct.pack('<h', int(28000 * math.exp(-i / 900) * math.sin(i * .02 + 9 * math.exp(-i / 300)))) for i in range(22050))
w.writeframes(one * 120)
P
paplay --client-name=click "$out/click.wav" & player=$!
# Something that says what it plays, the way music apps do.
python3 - <<'P' &
import dbus, dbus.service, dbus.mainloop.glib, time
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus(); name = dbus.service.BusName('org.mpris.MediaPlayer2.paplay', bus); start = time.time()
class Player(dbus.service.Object):
    @dbus.service.method('org.freedesktop.DBus.Properties', 'ss', 'v')
    def Get(self, _, key):
        about = {'xesam:title': 'Test song', 'xesam:artist': dbus.Array(['Kanye West'], 's'), 'xesam:album': 'Graduation', 'mpris:length': dbus.Int64(60000000)}
        return {'PlaybackStatus': 'Playing', 'Metadata': dbus.Dictionary(about, 'sv'), 'Position': dbus.Int64((time.time() - start) * 1e6)}[key]
    @dbus.service.method('org.freedesktop.DBus.Properties', 's', 'a{sv}')
    def GetAll(self, i): return dbus.Dictionary({k: self.Get(i, k) for k in ('PlaybackStatus', 'Metadata', 'Position')}, signature='sv')
Player(bus, '/org/mpris/MediaPlayer2'); GLib.MainLoop().run()
P
mpris=$!
trap 'kill $player $mpris 2> /dev/null || true; pulseaudio --kill || true' EXIT
sleep 2
pactl --version | head -1
pactl --format=json list sink-inputs
cd "$here/app"
COMPANION_ONLY=paplay cargo test --quiet hears_ -- --ignored --nocapture
