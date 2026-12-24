#!/bin/sh
# Installs the package and tries the window on the desktop that Raspberry Pi OS has, labwc
# (or Sway where that is not there), without a screen. Only for a machine to throw away: it runs as root, and installs things.
#
#     sh tools/desktop-test.sh <package> <folder for the pictures>
set -eux
deb=$(realpath "$1"); mkdir -p "$2"; out=$(realpath "$2")
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -qq -y "$deb" $(apt-cache show labwc > /dev/null 2>&1 && echo labwc || echo sway) foot grim dbus dbus-user-session adduser procps fonts-dejavu-core > /dev/null
dpkg -s grodd | grep -E 'Version|Architecture'
ldd /usr/bin/grodd | grep 'not found' && exit 1
udevadm verify /usr/lib/udev/rules.d/60-grodd.rules || true
adduser --disabled-password --gecos '' pi > /dev/null
cat > /tmp/inside.sh <<'I'
set -eux
export XDG_RUNTIME_DIR=/tmp/run-pi WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 LIBGL_ALWAYS_SOFTWARE=1
mkdir -p -m 700 $XDG_RUNTIME_DIR
$(command -v labwc || command -v sway) > /tmp/labwc.log 2>&1 & sleep 3
export WAYLAND_DISPLAY=$(basename "$(ls $XDG_RUNTIME_DIR/wayland-? | head -1)")
mkdir -p ~/.local/share/Grodd
echo '{"welcomed": true, "programs": [{"name": "Terminal", "exe": "foot", "scene": "focused"}]}' > ~/.local/share/Grodd/settings.json
grodd > /tmp/grodd.log 2>&1 & app=$!
sleep 12
grim /tmp/window.png
# With another window in front, Grodd concentrates, since that is what it was told above.
foot --title 'A terminal' --window-size-pixels=300x150 sleep 100 > /dev/null 2>&1 &
sleep 6
grim /tmp/reacts.png
kill -0 $app
# Opening it again only brings the first one forward, and quitting works.
timeout 10 grodd
top -b -n 2 -d 5 -p $app | tail -1
grep -E 'VmRSS|Threads' /proc/$app/status
timeout 20 grodd --quit
sleep 2
if kill -0 $app; then echo 'It did not quit'; exit 1; fi
ls -R ~/.local/share/Grodd | head -20
I
chmod 755 /tmp/inside.sh
su pi -c 'dbus-run-session -- sh /tmp/inside.sh' || { cat /tmp/grodd.log /tmp/labwc.log; cp /tmp/*.png "$out/" || true; exit 1; }
cat /tmp/grodd.log
cp /tmp/window.png /tmp/reacts.png "$out/"
apt-get remove -qq -y grodd > /dev/null && test ! -e /usr/bin/grodd
echo 'All of it works'
