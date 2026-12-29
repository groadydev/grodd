# Grodd

Meet **Grodd**, a small desk companion for a 128x64 display and a Raspberry Pi Pico W,
or an Arduino Uno R3 or Nano.
Grodd is Swedish for sprout. You can give yours another name
in the app.

**Status:** the design, the firmware and the app for Windows, Linux and macOS are written. Grodd
runs on a real Arduino. On Linux and macOS the app is new, and only tested by machines so far. The Pico firmware passes its tests on a PC, but has not run on
a real Pico W yet.

![Waking up](images/wake-up.gif)

The first time you open the app, a short guide shows how it works and helps you set up
your Arduino or Pico. It shows again after a reset, and you find it under General.

## The idea

The screen is the face, and nothing but the face: the eyes and the mouth act out the mood.

Open `index.html` in a browser to try every mood and screen, animated.

![Moods](images/moods.png)
![Themes](images/themes.png)
![Weather](images/weather.png)
![Screens](images/screens.png)

## Build it

You need a Raspberry Pi Pico W and a 0.96 inch 128x64 OLED with four pins
(SSD1306, I2C). Wire it with the USB cable unplugged. The pin order differs
between displays, so go by the names printed on yours.

| Display | Pico W |
| --- | --- |
| GND | GND, pin 38 |
| VCC | 3V3(OUT), pin 36 |
| SCL | GP5, pin 7 |
| SDA | GP4, pin 6 |

1. Download `Grodd Setup.exe` from the
   [latest release](https://github.com/groadydev/grodd/releases/latest)
   and run it. You need it for the firmware too: the app puts it on the Pico.
2. Hold the BOOTSEL button on the Pico W while you plug it into the PC.
3. In the app, open Pico and press Install. The Pico restarts and the companion
   wakes up. Later updates need no button.

Press BOOTSEL while the companion is running to step through the character, the clock, the
weather, how your PC is doing, the focus timer, a walk on your desktop, and back to the character. While there is music, one press swaps
the character and the music player instead, and pressing again quickly goes on to the clock.
It stays on the one you choose, and only the button or the app changes it.
The button needs the app to be running. It skips the weather until you pick a town, and the walk during a game or without Windows.

### With an Arduino

An Uno R3 or a Nano (ATmega328P) works too, copies included. All of Grodd does not
fit in one, so the PC draws and the Arduino shows it. When the PC is off, Grodd sleeps
and says that there is no PC, and you can [play a game](#games-without-a-pc) instead.

| Display | Uno R3 or Nano |
| --- | --- |
| GND | GND |
| VCC | 5V |
| SCL | A5 |
| SDA | A4 |

The display must take 5 volts, which most of these do. Then open Arduino in the app,
pick the port and press Install. That replaces the program that is on the Arduino.

### Wiping a board

Under Pico or Arduino in the app, Wipe erases everything on the board, not only Grodd.
That cannot be undone, but the board still works: press Install to put Grodd back, or
use it for something else. Grodd is sad while you decide, and waves goodbye before it goes.

- **Pico W:** all 2 MB of its memory. The part that shows up as a drive is built in and
  stays. Afterwards the Pico shows up as that drive each time you plug it in.
- **Arduino:** its program and what it has saved (EEPROM). Only the bootloader stays,
  since the Arduino needs it to accept new programs.

### Buttons

You can add up to four push buttons, on either board. Each goes between its pin and GND.
If a button has four legs, use two that are diagonal to each other.

| Button | Pico W | Uno R3 or Nano |
| --- | --- | --- |
| Next screen, like BOOTSEL | GP6, pin 9 | D2 |
| Previous song | GP7, pin 10 | D3 |
| Pause, and play again | GP8, pin 11 | D4 |
| Next song | GP9, pin 12 | D5 |
| The other side of each | GND, pin 8 or 13 | GND |

The music buttons work with apps that show their song in Windows, which most do. In most of
them, Previous first goes back to the start of the song, and to the one before if you
press again.

### Games without a PC

![Breakout and Grodd Run](images/arduino-games.png)

An Arduino with buttons has two games on it, for when it has power but no PC, from a phone
charger for example. Wait until Grodd sleeps, and press any button for the menu.

| Button | Menu | Breakout | Grodd Run |
| --- | --- | --- | --- |
| Next screen, D2 | The other game | Launch the ball | Jump |
| Previous, D3 | The other game | Left | Duck |
| Pause, D4 | Start | Launch the ball, and pause | Jump |
| Next, D5 | The other game | Right | Jump |

Hold D2 for a second to get back to the menu. In Grodd Run, a short press is a small jump, and it
gets faster the longer you last. The best scores stay when the power is off. With only the
button on D2 you can play Grodd Run: press for the other game, and hold to start the one that
was picked. When the PC comes back, the game ends and Grodd wakes up.

### Other displays

Wi-Fi is not used. On the Pico, for a 1.3 inch display (SH1106), set `FIRST_COLUMN` to 2 in
`firmware/scene/src/display.rs` and build the firmware again.

## It reacts to your PC

![Games](images/games.png)

The app is written in Rust, for Windows, [Linux and macOS](#linux-and-macos). This part is about
Windows, where its window needs WebView2, which is part
of Windows 11. Most people should use the installer from the
[latest release](https://github.com/groadydev/grodd/releases/latest). To
build the app yourself you need Rust and Node:

```
node tools/app.js
```

That makes `Grodd.exe`, a single file that needs nothing else from
this folder. For an installer, `Grodd Setup.exe`, install
[Inno Setup](https://jrsoftware.org/isinfo.php) and run:

```
node tools/app.js --installer
```

It installs for the current user, without administrator rights, on 64-bit Windows
10 (1809) or later. The app looks for a new version by itself, and puts
a dot next to General if there is one. Press Update there, or run a newer installer. Uninstall it in Windows Settings; take
the game mods out first, under Games in the app. The installer is not signed, so
Windows may warn about an unknown publisher.

Closing its window leaves it running next to the clock on the
taskbar. To quit, right-click the icon there.

The companion dresses up while a game is open, concentrates when you are in a code
editor, and falls asleep after five minutes without keyboard or mouse input. It also
talks: Johnny's lines in Cyberpunk, a random splash text in Minecraft, and "Okay",
"Cool" and "Yeah" in GTA. In any game with Batman in its name it wears his mask,
and in Fortnite it holds a SCAR.

In any other game it plays along, with a controller or with a keyboard and mouse,
whichever you use. When music plays, it puts on headphones and nods to the beat.
Press the button for a classic player instead, with the
cover in black and white and how far the song is.

![Music and other games](images/music-and-other-games.png)

![Nodding to music](images/music.gif)

Games from Steam, Epic and other shops are found by themselves, and so are those
Windows knows. Spotify, Apple Music, TIDAL and other well-known music apps are too.
You can add the ones it misses, under Programs and Music.

Songs in a browser count too, in Chrome, Edge, Firefox, Brave, Opera, Vivaldi and a few
more. A browser tells Windows what it plays, but not if it is a song, so that is worked
out from the rest: an album, a channel that belongs to an artist, or words like "Official
Video" in the title. Other videos are left alone, and now and then a song is too. Turn it
off with Songs in a browser, under Music.

Firmware 2.32 or later is
needed on the Pico: press Update on the Pico page.

In the app you can change:

- what it does in each game, and the lines it says
- which programs give it which mood, and which apps play music
- the clock and the weather
- which apps may hold up a sign, and when
- a focus timer, notes and reminders
- brightness, night dimming, and when the screen turns off
- the look of the app: Windows, macOS or Material You style, light or dark, and
  colours, including one for each game

### Out on the desktop

On Windows, Grodd can leave the screen through a portal and walk around on your desktop. It is
the last screen that the button steps to: one press lets Grodd out, and the next calls Grodd home. You can also do it under
Desktop in the app, or in the menu of the icon next to the clock. Grodd climbs on your windows,
rides along when you move them, sits down, dances to your music and sleeps when you are away. Click to
pet, drag to pick up, and right-click to send home. During games and anything else in full screen, Grodd stays home.

Grodd does parkour too: running jumps from window to window, somersaults, rolls, up the side of a window,
and back and forth between two that are close together. With "Climb on things in apps", buttons, cards and pictures
are part of the course. That is off until you turn it on, because Grodd then looks at the screen close by to find straight
edges. The picture is forgotten at once: nothing is saved, read or sent.

### Linux and macOS

| | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Needs | Windows 10 (1809) | Debian 12, Ubuntu 22.04, Raspberry Pi OS 12, or later | macOS 14.5 |
| File | `Grodd.Setup.exe` | `grodd_amd64.deb`, or `grodd_arm64.deb` for a Raspberry Pi | `Grodd.dmg` |
| Programs and games | Yes | Yes, see below | Yes, by the name of the app |
| Nodding to the beat | Yes | Yes | Yes, after you allow it |
| Song, artist and cover | Most music apps and browsers | Most music apps and browsers | Spotify and Apple Music |
| Notifications | Yes | Yes | No, macOS lets no app see them |
| Discord | Calls, and if you are muted | Calls, and if you are muted | Calls |
| Frames per second | Every game | Minecraft, with its mod | Minecraft, with its mod |
| Game mods | All three | Minecraft and Cyberpunk 2077 | Minecraft |

The files for Linux and macOS are in [Grodd 1.13.0](https://github.com/groadydev/grodd/releases/tag/v1.13.0). What came after it is only for Windows.

**Linux:** install the package with `sudo apt install ./grodd_arm64.deb`. GNOME and KDE on Wayland only tell about
programs made for X11, which most games are, so an editor may go unnoticed there. Raspberry Pi's own
desktop, Sway, Hyprland and everything on X11 tell about all of them. GNOME needs an extension
to show the icon next to the clock: without it, open Grodd again to get the window back. For the Cyberpunk mod, put
`WINEDLLOVERRIDES="version=n,b" %command%` in the game's launch options in Steam. Settings are
in `~/.local/share/Grodd`.

**macOS:** open the file and drag Grodd to Applications. It is not signed by Apple, so the first time you have to allow it
in System Settings, under Privacy & Security, with Open Anyway. It asks to hear the sound of your music
app, and to talk to Spotify and Apple Music. You can say no to either, and macOS asks again after an
update. Settings are in `~/Library/Application Support/Grodd`.

`node tools/app.js --installer` builds the file for the system it runs on. `.github/workflows/build.yml`
builds and tests all of them on GitHub.

### PC health, notifications and Discord

![PC health, notifications and calls](images/pc.png)

One more press of the button shows how busy the processor, the graphics card and the memory
are, how warm they get, and the frames per second while a game is open. Grodd sweats along.
Windows does not tell how warm the processor is, so that number needs
[Libre Hardware Monitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)
to run with its Remote Web Server on. Windows itself counts the frames, so nothing is added
to the game, but it only lets some accounts do that. PC Health in the app has a
button that adds yours, if it is needed.

When an app shows a notification, Grodd holds up a sign with the name of that app. During a
call in Discord, or in Vesktop and others like it, it wears a headset. The microphone on it is
crossed out when it is muted in Windows. Discord does not tell if you muted yourself with
its own button, so that does not show.

### What it looks at

The app looks at the names of open programs and window titles, and they stay on your
PC. Of a notification it takes the name of the app, and never what it says. It knows that you
are in a call because Discord has the microphone open, and does not open it itself.
 To find the beat it listens to the sound of your music app or browser, only while music plays
(on Windows 10, to everything your speakers play). It never uses the microphone.
It remembers the speed and beats of each song in `songs.json` next to the settings, under
a code instead of its name, so it is on the beat right away the next time. Music has
buttons for half and double speed, and to switch the memory off or empty it. 
It uses the internet for three things. The weather comes from
[Open-Meteo.com](https://open-meteo.com), and only once you search for a town. Open-Meteo gets what you search for, the town's
position and your internet address. It asks GitHub for a
new version when it starts, every few hours, when you open General and when you press
Check for updates. And when you install a game mod that needs something you do not have,
it gets that too, from GitHub or fabricmc.net, after asking you. Settings are kept in
`%LOCALAPPDATA%\Grodd`.

GTA 6 is recognised when it runs through VODKA. The launcher alone does not
count. GTA V and GTA IV use the same outfit.

### Wanted level, missions and deaths

![Missions and deaths](images/missions-and-deaths.png)

Small mods tell the companion about your game while you play. They only
read, and change nothing. It shows your stars, announces a new mission, keeps
its name at the bottom right, and dies when you do.

In GTA 6 it also follows your Criminal Profile: calm and collected as a
Professional, and more violent at every step down to Irredeemable.

![Criminal profiles](images/criminal-profiles.png)

![Flatlined](images/death-cyberpunk.gif) ![Wasted](images/death-gta.gif)

| Game | Needs | Shows |
| --- | --- | --- |
| Cyberpunk 2077 | [Cyber Engine Tweaks](https://github.com/maximegmd/CyberEngineTweaks) | 5 stars, jobs, deaths |
| GTA 6 | VODKA with [VISE](https://github.com/letilav0/VISE) | 6 stars, missions, deaths |
| Minecraft for Java | Fabric, Quilt, Forge or NeoForge | hearts, night, creepers, deaths |

Install or remove them under Games in the app. If Cyber Engine Tweaks, VISE or a mod loader
is missing, the app asks, and then downloads the newest one from its makers and installs it.
It only adds files, and never replaces yours. VODKA you have to get yourself.
Without the mods, only the outfits and lines are shown. Cyber Engine Tweaks must support your game version: after a
game update, update it too.

### Minecraft

![Minecraft](images/minecraft.png)

One file works with all four mod loaders. The app finds Minecraft in Prism Launcher, MultiMC,
PolyMC, CurseForge, the Modrinth App, ATLauncher, GDLauncher, Technic, the FTB App and
Minecraft's own launcher, and puts it in every one that has a mod loader. If only
Minecraft's own launcher is there, without any, the app can add Fabric to it. For anything
else, press Show the file and put that in the `mods` folder.

It has been played with Fabric, Forge and NeoForge in Minecraft 26.3. It is made to work in
older versions, from 1.7.10, and with Quilt too, but nobody has tried those yet.
`node tools/minecraft.js` builds it from `mods/minecraft/`, and needs a JDK.

### Themes

Under Themes in the app you choose what everyone wears: santa hats with snow, witch hats
with bats, flower crowns, crab hats and more, 21 in all. The theme follows along to every
screen. It can also dress up for the holidays by
itself, going by the date on your PC.

The weather on the screen can be picked by itself too: sunshine, a clear night, clouds,
fog, rain, thunder, snow, hail, wind or falling leaves, with any theme or none. A switch
makes it match the weather outside, once you have picked a town.

A Pico needs firmware 2.34 for all this, 2.35 to wave goodbye, 2.39 for PC health,
notifications, calls and Minecraft's hearts, 2.40 for Batman
and Fortnite, and 2.41 for the portal. An Arduino needs program 4 for its
games, and nothing new for the rest.

## Design rules

- 128x64, 1 bit per pixel. No greys: the blush is a checkerboard.
- Rows 0-15 hold hats, labels and accents. Rows 16-63 hold the face or
  content. Only the Minecraft helmet, Batman's mask and some faces for music cross the line, so
  two-tone yellow/blue panels work too.
- At most 30% of the pixels are lit, to go easy on an OLED. Several faces at once,
  for songs by more than one artist, can reach about half.
- Moods change through a blink: shut on the old face, open on the new one.
- On information screens the face shrinks to the left and keeps reacting.

The time, weather and message in the pictures are sample data.

## Files

| Path | What it is |
| --- | --- |
| `design/companion.js` | The design itself. Everything else is generated from it. |
| `design/preview.html` | Template for the preview page |
| `index.html`, `images/` | Generated. Rebuild with `node tools/build.js` |
| `app/src/` | The app, in Rust. What differs is in `windows/`, `linux/` and `mac/` |
| `app/ui/` | What its window looks like |
| `app/installer.iss`, `app/linux/`, `app/mac/` | What its installers need |
| `firmware/grodd.uf2` | The finished firmware |
| `firmware/scene/` | Drawing code, messages and display driver, in Rust |
| `firmware/pico/` | The program that runs on the Pico W |
| `firmware/arduino/` | The program that runs on the Arduino |
| `firmware/grodd-arduino.bin` | The same, finished |
| `mods/` | The game mods. The app installs them |
| `tools/check.js` | Checks the rules above. Run `node tools/check.js` |
| `tools/covers.js` | Draws the covers in `design/covers` for the app. Run `node tools/covers.js` |

Building the images needs Python with Pillow. Test the app with `cargo test` in `app`.

### Building the firmware

Needs Rust. After changing the design, copy the change into `firmware/scene/src/lib.rs`
too. The test tells you if a single pixel differs.

```
rustup target add thumbv6m-none-eabi
cargo install elf2uf2-rs
node tools/firmware-art.js
node tools/firmware-test.js
cd firmware/scene
cargo test
cd ../pico
cargo build --release
elf2uf2-rs target/thumbv6m-none-eabi/release/grodd ../grodd.uf2
```

The Arduino's program needs [arduino-cli](https://arduino.github.io/arduino-cli/) with
the `arduino:avr` boards. `cargo test` in `app` runs the result on a simulated Uno.

```
arduino-cli core install arduino:avr
node tools/arduino.js
```

Then build the app again, since the firmware is inside it.

## License

[MIT](LICENSE)
