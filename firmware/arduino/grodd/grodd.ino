// Grodd for an Arduino Uno R3 or Nano (ATmega328P) and a 128x64 display.
//
// Display: SDA on A4, SCL on A5, VCC on 5V, GND on GND. Push buttons, if there are any,
// go between GND and D2 (next screen), D3 (previous song), D4 (pause) or D5 (next song).
//
// All of Grodd does not fit in here, so the PC draws and sends what changed, see
// app/src/arduino.rs. Without the PC, Grodd sleeps and says so, and any button opens
// the games in games.h.
//
// A message: 0xa5, what it is, column, length, that many bytes, and a checksum.
//   0-7   pixels for that page of the display
//   0x10  brightness, then 1 for upside down + 2 for inverted + 4 for off
//   0x20  the picture is complete; 1 if every pixel was sent. Answered with "ok",
//         "lost" to get every pixel again, or "nodisplay"
//   0x30  who is there? Answered with "grodd" and the version
#include <avr/eeprom.h>
#include <util/atomic.h>
#include <util/crc16.h>

// Shown in the app. Raise it together with VERSION in app/src/arduino.rs.
const char HELLO[] = "grodd 4\n";
const byte BUTTONS = 4, FIRST = 2; // on D2, D3 and so on
const char *const PRESSED[BUTTONS] = { "button\n", "previous\n", "pause\n", "next\n" };
const unsigned long SLEEP = 10000, DARK = 600000; // how long after the PC goes quiet
const unsigned long START = 5000;                 // time for the PC to say something at first

// ------------------------------------------------------------------ the cable
// Its own receiver, since the usual one keeps only 64 bytes. The display is slower
// than the cable, and a whole picture is 1085 bytes, most of which must wait here.
const unsigned RING = 1024;
volatile byte ring[RING];
volatile unsigned head = 0, tail = 0;

ISR(USART_RX_vect) {
  byte b = UDR0;
  unsigned next = (head + 1) % RING;
  if (next != tail) { ring[head] = b; head = next; }
}

int hear() {
  int b = -1;
  ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
    if (tail != head) { b = ring[tail]; tail = (tail + 1) % RING; }
  }
  return b;
}

void say(const char *text) {
  for (; *text; text++) {
    while (!(UCSR0A & _BV(UDRE0))) {}
    UDR0 = *text;
  }
}

// ---------------------------------------------------------------- the display
byte address = 0; // 0 while there is no display
byte brightness = 0x8f, look = 0;

// Every wait has an end, so a loose wire cannot hang it.
bool wire(byte control, byte good) {
  TWCR = control | _BV(TWINT) | _BV(TWEN);
  for (unsigned n = 0; !(TWCR & _BV(TWINT)); n++) if (n > 4000) return false;
  return (TWSR & 0xf8) == good;
}
bool put(byte b) {
  TWDR = b;
  return wire(0, 0x28);
}
bool begin(byte to, byte what) {
  if (!wire(_BV(TWSTA), 0x08)) return false;
  TWDR = to << 1;
  return wire(0, 0x18) && put(what);
}
void finish(bool good) {
  TWCR = _BV(TWINT) | _BV(TWEN) | _BV(TWSTO);
  for (unsigned n = 0; (TWCR & _BV(TWSTO)) && n < 4000; n++) {}
  if (!good) { TWCR = 0; address = 0; }
}
void commands(const byte *list, byte n) {
  if (!address) return;
  bool good = begin(address, 0x00);
  while (good && n--) good = put(*list++);
  finish(good);
}
void pixels(byte page, byte column, const byte *from, byte n) {
  const byte place[] = { (byte)(0xb0 | page), (byte)(column & 15), (byte)(0x10 | column >> 4) };
  commands(place, 3);
  if (!address) return;
  bool good = begin(address, 0x40);
  while (good && n--) good = put(*from++);
  finish(good);
}
void turnOn(bool on) {
  const byte c = on ? 0xaf : 0xae;
  commands(&c, 1);
}
void applyLook() {
  // Upright has the pins at the top.
  const byte list[] = { (byte)(look & 1 ? 0xa0 : 0xa1), (byte)(look & 1 ? 0xc0 : 0xc8), (byte)(look & 2 ? 0xa7 : 0xa6), 0x81, brightness };
  commands(list, sizeof list);
}
bool findDisplay() {
  static const byte SETUP[] = {
    0xae, 0xd5, 0x80, 0xa8, 63, 0xd3, 0, 0x40, 0x8d, 0x14, 0x20, 0x02,
    0xda, 0x12, 0xd9, 0xf1, 0xdb, 0x40, 0xa4, 0x2e,
  }; // the same as in firmware/scene/src/display.rs
  for (byte a = 0x3c; a <= 0x3d; a++) {
    address = a;
    commands(SETUP, sizeof SETUP);
    if (address) { applyLook(); return address; }
  }
  return false;
}

#include "games.h"

// --------------------------------------------------------------- the messages
unsigned long heard = 0;  // when the PC last said something
bool ever = false;        // if it ever did
bool asleep = true;       // showing its own pictures
bool stale = true;        // the display does not show what the PC thinks
byte message[4 + 128 + 1];
byte got = 0;

void obey() {
  const byte kind = message[1], column = message[2], n = message[3], *data = message + 4;
  heard = millis();
  ever = true;
  if (asleep) { asleep = false; stale = true; stopPlaying(); }
  if (kind < 8) {
    if (column + n <= 128) pixels(kind, column, data, n);
  } else if (kind == 0x10 && n == 2) {
    brightness = data[0];
    look = data[1];
    applyLook();
    if (!stale) turnOn(!(look & 4));
  } else if (kind == 0x20 && n == 1) {
    if (!address) {
      stale = true;
      say(findDisplay() ? "lost\n" : "nodisplay\n");
    } else if (stale && !data[0]) {
      say("lost\n");
    } else {
      // Turned on only once the first picture is there, so no noise flashes.
      if (stale) turnOn(!(look & 4));
      stale = false;
      say("ok\n");
    }
  } else if (kind == 0x30) {
    say(HELLO);
  }
}

void take(byte b) {
  if (got == 0 && b != 0xa5) return;
  message[got++] = b;
  if (got < 5) {
    if (got == 4 && b > 128) got = 0;
    return;
  }
  if (got < 5 + message[3]) return;
  byte sum = 0;
  for (byte i = 1; i < got - 1; i++) sum = _crc8_ccitt_update(sum, message[i]);
  got = 0;
  if (sum == b) obey();
}

// ---------------------------------------------------------------- on its own
void alone(unsigned long now, unsigned long quiet) {
  static unsigned long tried = 0;
  static byte page = 0;
  static bool lit = false;
  if (!asleep) { asleep = true; page = 0; lit = false; look &= 1; brightness = 0x20; address = 0; }
  if (!address) {
    if (now - tried < 500) return;
    tried = now;
    brightness = 0x20;
    page = 0;
    lit = false;
    if (!findDisplay()) return;
  }
  if (min(quiet, now - touched) > DARK) {
    if (lit) turnOn(false);
    lit = false;
    stopPlaying();
    return;
  }
  // One page at a time, so the PC never has to wait long.
  if (page == 0) play(now);
  drawPage(page);
  pixels(page, 0, line, 128);
  if (++page < 8) return;
  page = 0;
  if (!lit) turnOn(true);
  lit = true;
}

void setup() {
  for (byte i = 0; i < BUTTONS; i++) pinMode(FIRST + i, INPUT_PULLUP);
  loadBest();
  digitalWrite(SDA, HIGH); // most displays bring their own, this helps the others
  digitalWrite(SCL, HIGH);
  TWSR = 0;
  TWBR = (F_CPU / 400000 - 16) / 2;
  UBRR0 = F_CPU / 8 / 500000 - 1; // exactly 500000 baud
  UCSR0A = _BV(U2X0);
  UCSR0C = _BV(UCSZ01) | _BV(UCSZ00);
  UCSR0B = _BV(RXCIE0) | _BV(RXEN0) | _BV(TXEN0);
}

void loop() {
  static unsigned long last = 0, looked = 0;
  static byte held = 0xff; // a button held since the start is not a press
  for (int b; (b = hear()) >= 0;) {
    take(b);
    last = millis();
  }
  const unsigned long now = millis();
  if (got && now - last > 50) got = 0; // the rest is not coming
  if (now - looked >= 30) {            // slow enough to skip a button's bouncing
    looked = now;
    for (byte i = 0; i < BUTTONS; i++) {
      const bool down = digitalRead(FIRST + i) == LOW;
      if (down && !(held & _BV(i))) {
        if (ever && now - heard < 3000) say(PRESSED[i]);
        else if (asleep) press(i, now);
      }
      if (down) held |= _BV(i); else held &= ~_BV(i);
    }
    if (asleep) hold(held, now);
  }
  if (scene || now - heard > (ever ? SLEEP : START)) alone(now, now - heard);
}
