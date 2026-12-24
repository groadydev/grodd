// The games, for when there is no PC: Breakout, and a run where Grodd jumps over cacti.
//
// The buttons, from D2: screen, previous, pause, next. Holding the first goes back.
// There is no memory for a whole picture, so it is drawn a strip of 8 rows at a time.
#include "sleep.h"
#include "art.h"

enum Scene : byte { NAP, MENU, BREAKOUT, RUN, OVER };
enum Key : byte { SCREEN, PREVIOUS, PAUSE, NEXT };
const byte STEP = 20;                       // ms: how often things move
const unsigned long BORED = 60000;          // a menu nobody touches makes way for the nap
const int PANEL = 49;                       // where the words begin, as in the design

Scene scene = NAP;
Scene game = BREAKOUT;                      // the one picked in the menu, or just played
byte keys = 0;                              // held right now
byte taps = 0;                              // pressed since the last step
bool spent = true;                          // the held button already did its thing
unsigned long touched = 0, pressedAt = 0, changedAt = 0;
unsigned score = 0;
bool record = false;
unsigned best[2];                           // of Breakout, and of the run

// ---------------------------------------------------------------- the best ones
const unsigned MARK = 0x4730;               // so another program's leftovers do not count
uint16_t *const SAVED = 0;                  // the mark, then the best ones
void loadBest() {
  const bool ours = eeprom_read_word(SAVED) == MARK;
  for (byte i = 0; i < 2; i++) best[i] = ours ? eeprom_read_word(SAVED + 1 + i) : 0;
}
void keepBest() {
  unsigned &b = best[game == RUN];
  record = score > b;
  if (!record) return;
  b = score;
  for (byte i = 0; i < 2; i++) eeprom_update_word(SAVED + 1 + i, best[i]);
  eeprom_update_word(SAVED, MARK);
}

// ------------------------------------------------------------------ the drawing
byte line[128];
int top; // the first row of the strip

void column(int x, int y, byte bits) {
  y -= top;
  if (x < 0 || x > 127 || y <= -8 || y >= 8) return;
  line[x] |= y < 0 ? bits >> -y : bits << y;
}
void box(int x, int y, int w, int h, bool on = true) {
  byte bits = 0;
  for (byte i = 0; i < 8; i++) if (top + i >= y && top + i < y + h) bits |= _BV(i);
  if (!bits) return;
  for (; w--; x++) if (x >= 0 && x < 128) { if (on) line[x] |= bits; else line[x] &= ~bits; }
}
void art(const byte *picture, int x, int y) {
  const byte w = pgm_read_byte(picture++), h = pgm_read_byte(picture++);
  for (byte p = 0; p < h; p++, y += 8) {
    if (y <= top - 8 || y >= top + 8) { picture += w; continue; }
    for (byte i = 0; i < w; i++) column(x + i, y, pgm_read_byte(picture++));
  }
}
// Draws a letter, or only measures it.
int letter(char c, int x, int y, bool draw) {
  const byte *l = LETTERS[c - ' '], n = pgm_read_byte(l);
  if (draw) for (byte i = 0; i < n; i++) column(x + i, y, pgm_read_byte(l + 1 + i));
  return x + n + 1;
}
int text(const char *say, int x, int y, bool draw = true) {
  while (const char c = pgm_read_byte(say++)) x = letter(c, x, y, draw);
  return x;
}
int number(unsigned n, int x, int y, bool draw = true) {
  char digits[6];
  utoa(n, digits, 10);
  for (const char *c = digits; *c; c++) x = letter(*c, x, y, draw);
  return x;
}
void middle(const char *say, int x, int y) { text(say, x - text(say, 0, 0, false) / 2, y); }
void counted(const char *say, unsigned n, int x, int y) {
  x -= number(n, text(say, 0, 0, false), 0, false) / 2;
  number(n, text(say, x, y), y);
}

unsigned dice = 1;
unsigned roll(unsigned sides) {
  dice ^= dice << 7;
  dice ^= dice >> 9;
  dice ^= dice << 8;
  return dice % sides;
}

// -------------------------------------------------------------------- Breakout
const byte ROWS = 5, WALL = 12, BRICK_W = 16, BRICK_H = 4; // with the gap to the next
const byte PADDLE_W = 24, PADDLE_Y = 61, BALL = 3, CEILING = 9;
const byte LEVELS[][ROWS] PROGMEM = {
  { 0xff, 0xff, 0xff, 0xff, 0x00 },
  { 0x66, 0x66, 0x00, 0x42, 0x3c }, // Grodd
  { 0x55, 0xaa, 0x55, 0xaa, 0x55 },
  { 0x18, 0x3c, 0x7e, 0xff, 0xff },
  { 0xff, 0x81, 0xbd, 0x81, 0xff },
  { 0xff, 0xff, 0xff, 0xff, 0xff },
};
byte bricks[ROWS], level, lives, speed;
int ballX, ballY, goX, goY; // in 1/64 pixel
int paddle;                 // in pixels
byte slide;                 // for how long it has been moving
bool waiting, paused;       // the ball is on the paddle; the game stands still

void nextLevel() {
  memcpy_P(bricks, LEVELS[level % (sizeof LEVELS / ROWS)], ROWS);
  level++;
  speed = min(66 + level * 6, 100);
  waiting = true;
}
void startBreakout() {
  level = 0;
  lives = 3;
  paddle = 64 - PADDLE_W / 2;
  paused = false;
  nextLevel();
}
void aim(char x, char y) { // a direction, 64 long
  goX = x * speed / 64;
  goY = y * speed / 64;
}
// Takes away a brick that the ball touches.
bool knock() {
  for (byte i = 0; i < 4; i++) {
    const int x = ballX / 64 + (i & 1 ? BALL - 1 : 0), y = ballY / 64 + (i & 2 ? BALL - 1 : 0) - WALL;
    if (y < 0 || y >= ROWS * BRICK_H || y % BRICK_H == BRICK_H - 1 || x % BRICK_W == BRICK_W - 1) continue;
    const byte row = y / BRICK_H, one = 0x80 >> (x / BRICK_W);
    if (!(bricks[row] & one)) continue;
    bricks[row] &= ~one;
    score += ROWS - row;
    if (speed < min(94 + level * 6, 140)) speed++; // faster, but not much at first
    return true;
  }
  return false;
}
void stepBreakout() {
  if (taps & _BV(PAUSE) && !waiting) paused = !paused;
  if (paused) return;
  const bool left = keys & _BV(PREVIOUS), right = keys & _BV(NEXT);
  if (left != right) {
    if (slide < 255) slide++;
    const char by = slide < 3 ? 1 : slide < 6 ? 2 : 3;
    paddle = constrain(paddle + (left ? -by : by), 0, 128 - PADDLE_W);
  } else slide = 0;
  if (waiting) {
    ballX = (paddle + PADDLE_W / 2 - 1) * 64;
    ballY = (PADDLE_Y - BALL) * 64;
    if (taps & (_BV(PAUSE) | _BV(SCREEN))) {
      waiting = false;
      aim(roll(2) ? 30 : -30, -56);
    }
    return;
  }
  ballX += goX;
  if (ballX < 0 || ballX > (128 - BALL) * 64) { goX = -goX; ballX = constrain(ballX, 0, (128 - BALL) * 64); }
  if (knock()) { ballX -= goX; goX = -goX; }
  ballY += goY;
  if (ballY < CEILING * 64) { goY = abs(goY); ballY = CEILING * 64; }
  if (knock()) { ballY -= goY; goY = -goY; }
  const int x = ballX / 64, y = ballY / 64, on = x + BALL - 1 - paddle; // how far along the paddle
  if (goY > 0 && y + BALL > PADDLE_Y && y < PADDLE_Y + 1 && on >= 0 && on < PADDLE_W + BALL - 1) {
    static const char AIM[][2] PROGMEM = { { -54, -34 }, { -41, -49 }, { -18, -61 }, { 18, -61 }, { 41, -49 }, { 54, -34 } };
    const byte zone = on * 6 / (PADDLE_W + BALL - 1);
    aim(pgm_read_byte(&AIM[zone][0]), pgm_read_byte(&AIM[zone][1]));
    ballY = (PADDLE_Y - BALL) * 64;
  }
  byte rest = 0;
  for (byte i = 0; i < ROWS; i++) rest |= bricks[i];
  if (!rest) return nextLevel();
  if (y > 63) {
    waiting = true;
    if (!--lives) { keepBest(); scene = OVER; }
  }
}
void drawBreakout() {
  number(score, 0, 0);
  for (byte i = 1; i < lives; i++) box(128 - i * 6, 2, BALL, BALL);
  box(0, 8, 128, 1);
  for (byte r = 0; r < ROWS; r++) for (byte c = 0; c < 8; c++) {
    if (!(bricks[r] & 0x80 >> c)) continue;
    box(c * BRICK_W, WALL + r * BRICK_H, BRICK_W - 1, BRICK_H - 1);
    if (r & 1) box(c * BRICK_W + 1, WALL + r * BRICK_H + 1, BRICK_W - 3, 1, false);
  }
  box(paddle, PADDLE_Y, PADDLE_W, 3);
  box(ballX / 64, ballY / 64, BALL, BALL);
  if (scene == OVER) return;
  if (paused) middle(PSTR("Paused"), 64, 43);
  else if (waiting) counted(PSTR("Level "), level, 64, 43);
}

// ----------------------------------------------------------------------- the run
const byte GROUND = 58, ME_X = 8, THINGS = 4;
enum Kind : byte { NOTHING, SMALL_ONE, TALL_ONE, TWO, LOW_BIRD, HIGH_BIRD };
struct Thing { Kind kind; int x; } things[THINGS]; // x in 1/32 pixel
int high, rise;       // over the ground, in 1/32 pixel
int pace, gap;        // the same, for the ground
unsigned long far;    // how far he ran
unsigned steps;
bool ducks;

void startRun() {
  for (Thing &t : things) t.kind = NOTHING;
  high = rise = 0;
  pace = 52;
  gap = 40 * 32;
  far = steps = 0;
  ducks = false;
}
const byte *pictureOf(Kind k) {
  switch (k) {
    case TALL_ONE: return TALL;
    case LOW_BIRD: case HIGH_BIRD: return steps & 8 ? BIRD_A : BIRD_B;
    default: return SMALL;
  }
}
byte wide(Kind k) { return k == TALL_ONE ? 9 : k == TWO ? 15 : k == SMALL_ONE ? 7 : 12; }
int headOf(Kind k) { return GROUND - (k == TALL_ONE ? 16 : k == LOW_BIRD ? 11 : k == HIGH_BIRD ? 21 : 12); }

void stepRun() {
  steps++;
  if (steps % 5 == 0) score++;
  if (steps % 64 == 0 && pace < 104) pace++;
  far += pace;
  // Previous ducks, and the others jump. Letting go early makes it a smaller jump.
  ducks = keys & _BV(PREVIOUS);
  const byte jump = _BV(SCREEN) | _BV(PAUSE) | _BV(NEXT);
  if (!high && taps & jump) rise = 110;
  if (high || rise) {
    high += rise;
    rise -= ducks ? 20 : 7;
    if (rise > 40 && !(keys & jump)) rise = 40;
    if (high <= 0) high = rise = 0;
  }
  gap -= pace;
  for (Thing &t : things) {
    if (t.kind == NOTHING) {
      if (gap > 0) continue;
      const byte r = roll(score > 150 ? 12 : 8);
      t.kind = r < 3 ? SMALL_ONE : r < 6 ? TALL_ONE : r < 8 ? TWO : r < 10 ? LOW_BIRD : HIGH_BIRD;
      t.x = 128 * 32;
      gap = pace * 48 + roll(70) * 32; // always enough to land and jump again
      continue;
    }
    t.x -= pace;
    const int x = t.x >> 5, y = headOf(t.kind), feet = GROUND - (high >> 5), w = wide(t.kind);
    if (x < -w) { t.kind = NOTHING; continue; }
    const bool low = ducks && !high;
    const int head = feet - (low ? 9 : 14), tail = y + (t.kind >= LOW_BIRD ? 7 : 16);
    // A little kinder than the pictures.
    if (x + 2 < ME_X + (low ? 16 : 12) && x + w - 2 > ME_X + 2 && feet - 1 > y + 1 && head + 1 < tail) {
      keepBest();
      scene = OVER;
    }
  }
}
void drawRun() {
  const bool over = scene == OVER;
  const unsigned way = far >> 5;
  if (score / 300 & 1) {
    art(MOON, 104, 12);
    for (byte i = 0; i < 7; i++) box((i * 37 + 9) % 100, 11 + i * 11 % 25, 1, 1);
  } else art(SUN, 102, 11);
  for (byte i = 0; i < 2; i++) art(CLOUD, 150 - (int)((way / 4 + i * 85) % 170), 14 + i * 9);
  box(0, GROUND, 128, 1);
  if (top == 56) for (byte x = 0; x < 128; x++) {
    const byte h = (byte)((way + x) * 73) ^ (byte)((way + x) >> 3) * 29;
    if (h < 9) line[x] |= h & 1 ? 0x10 : 0x40;
  }
  for (const Thing &t : things) {
    if (t.kind == NOTHING) continue;
    art(pictureOf(t.kind), t.x >> 5, headOf(t.kind));
    if (t.kind == TWO) art(SMALL, (t.x >> 5) + 8, headOf(t.kind));
  }
  const bool foot = steps / 5 & 1;
  const byte *me = over ? OUCH : high ? LEAP : ducks ? foot ? DUCK_A : DUCK_B : foot ? RUN_A : RUN_B;
  const int feet = GROUND - (high >> 5);
  art(me, ME_X, feet - (me == DUCK_A || me == DUCK_B ? 9 : 14));
  if (!over) number(score, 128 - number(score, 0, 0, false) + 1, 0);
}

// --------------------------------------------------------------- around the games
void begin(Scene which) {
  game = scene = which;
  score = 0;
  changedAt = millis();
  dice = micros() | 1;
  which == RUN ? startRun() : startBreakout();
}
void stopPlaying() {
  if (scene == BREAKOUT || scene == RUN) keepBest();
  scene = NAP;
}
void toMenu() {
  if (scene == BREAKOUT || scene == RUN) keepBest();
  scene = MENU;
  changedAt = millis();
}
void press(byte key, unsigned long now) {
  touched = pressedAt = now;
  spent = false;
  if (scene == NAP) { toMenu(); spent = true; }
  else if (scene != MENU) taps |= _BV(key);
  else if (key == PAUSE) { begin(game); spent = true; }
  else game = game == RUN ? BREAKOUT : RUN;
}
void hold(byte held, unsigned long now) {
  keys = held & 15;
  if (keys) touched = now;
  if (spent || !(keys & _BV(SCREEN)) || now - pressedAt < 800) return;
  spent = true; // long enough
  if (scene == MENU) { // it moved on when it went down
    begin(game == RUN ? BREAKOUT : RUN);
  } else if (scene != NAP) toMenu();
}
// Moves everything, before a new picture is drawn.
void play(unsigned long now) {
  static unsigned long clock = 0;
  static Scene was = NAP;
  static unsigned long overAt = 0;
  if (scene != was) { was = scene; clock = now; if (scene == OVER) overAt = now; taps = 0; }
  if ((scene == MENU || scene == OVER) && now - touched > BORED) scene = NAP;
  if (scene == OVER) {
    // Not at once, since you may still be pressing.
    if (now - overAt < 700) taps = 0;
    if (taps && !(taps & _BV(SCREEN) && keys & _BV(SCREEN))) { taps = 0; begin(game); }
    return;
  }
  for (byte n = 0; now - clock >= STEP && (scene == BREAKOUT || scene == RUN); clock += STEP) {
    if (++n > 6) { clock = now; break; }
    scene == RUN ? stepRun() : stepBreakout();
    taps = 0;
  }
}
void drawOver() {
  const int x = game == RUN ? 32 : 20; // so he can be seen
  box(x, 14, 88, 36, false);
  box(x + 1, 15, 86, 34);
  box(x + 2, 16, 84, 32, false);
  middle(PSTR("Game over"), x + 44, 19);
  counted(PSTR("Score "), score, x + 44, 29);
  if (record) middle(PSTR("New record!"), x + 44, 39);
  else counted(PSTR("Best "), best[game == RUN], x + 44, 39);
}
void drawMenu(unsigned long now) {
  art(HAPPY, 0, 0);
  text(PSTR("Games"), PANEL, 5);
  const byte at = game == RUN ? 34 : 21;
  text(PSTR("Breakout"), PANEL + 8, 21);
  text(PSTR("Grodd Run"), PANEL + 8, 34);
  for (byte i = 0; i < 4; i++) box(PANEL + i, at + i, 1, 7 - i * 2);
  if ((now - changedAt) / 2500 & 1) number(best[game == RUN], text(PSTR("Best "), PANEL, 54), 54);
  else text(PSTR("Pause: start"), PANEL, 54);
}
void drawNap(byte page, unsigned long now) {
  static byte frame = 0;
  static bool hint = false;
  if (page == 0) {
    frame = now / SLEEP_STEP % SLEEP_FRAMES;
    hint = now / SLEEP_STEP / SLEEP_FRAMES & 1; // every other round
  }
  memcpy_P(line, SLEEPING[frame][page], 128);
  if (!hint) return;
  memset(line + PANEL, 0, 128 - PANEL);
  text(PSTR("Got buttons?"), PANEL, 5);
  text(PSTR("Press one"), PANEL, 21);
  text(PSTR("to play"), PANEL, 32);
  text(PSTR("a game."), PANEL, 43);
}
void drawPage(byte page) {
  static unsigned long now; // the same for the whole picture
  if (page == 0) now = millis();
  top = page * 8;
  memset(line, 0, sizeof line);
  switch (scene) {
    case NAP: return drawNap(page, now);
    case MENU: return drawMenu(now);
    case BREAKOUT: return drawBreakout();
    case RUN: return drawRun();
    case OVER:
      game == RUN ? drawRun() : drawBreakout();
      return drawOver();
  }
}
