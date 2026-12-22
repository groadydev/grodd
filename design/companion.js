/* Desktop companion: the screen design, as code.
 *
 * Every frame is a 128x64, 1-bit image. This file is the source of truth:
 * the preview page and the PNGs in images/ are both generated from it.
 *
 * Layout rule: rows 0-15 hold the sprout, labels and accents.
 *              rows 16-63 hold the face or the screen's content.
 */
(function (root) {
  const W = 128, H = 64;

  // ---------------------------------------------------------------- canvas
  class Frame {
    constructor() { this.px = new Uint8Array(W * H); this.clipped = 0; }
    set(x, y, c = 1) {
      x = Math.round(x); y = Math.round(y);
      if (x >= 0 && x < W && y >= 0 && y < H) this.px[y * W + x] = c;
      else if (c) this.clipped++;
    }
    rect(x, y, w, h, c = 1) {
      for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) this.set(x + i, y + j, c);
    }
    // Filled disc / ellipse centred on (cx, cy); .5 centres give even sizes.
    disc(cx, cy, rx, ry = rx, c = 1) {
      for (let y = Math.ceil(cy - ry); y <= cy + ry; y++)
        for (let x = Math.ceil(cx - rx); x <= cx + rx; x++)
          if (((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1) this.set(x, y, c);
    }
    round(x, y, w, h, r, c = 1) {
      for (let j = 0; j < h; j++) for (let i = 0; i < w; i++)
        if (inRound(i, j, w, h, r)) this.set(x + i, y + j, c);
    }
    art(rows, x, y, c = 1) {
      rows.forEach((row, j) => [...row].forEach((ch, i) => { if (ch === '#') this.set(x + i, y + j, c); }));
    }
    text(str, x, y, scale = 1, c = 1) {
      for (const ch of str) {
        const g = glyph(ch);
        g.forEach((bits, i) => {
          for (let j = 0; j < 8; j++) if (bits >> j & 1) this.rect(x + i * scale, y + j * scale, scale, scale, c);
        });
        x += (g.length + 1) * scale;
      }
      return x;
    }
  }

  function inRound(i, j, w, h, r) {
    r = Math.min(r, w / 2, h / 2);
    const x = i + 0.5, y = j + 0.5;
    const dx = Math.max(r - x, x - (w - r), 0), dy = Math.max(r - y, y - (h - r), 0);
    return dx * dx + dy * dy <= r * r;
  }

  // ------------------------------------------------------------ small text
  // Classic 5x7 column font, ASCII 32-122. Blank side columns are trimmed.
  const FONT = ('0000000000 00005F0000 0007000700 147F147F14 242A7F2A12 2313086462 3649562050 0008070300 ' +
    '001C224100 0041221C00 2A1C7F1C2A 08083E0808 0080703000 0808080808 0000606000 2010080402 ' +
    '3E5149453E 00427F4000 7249494946 2141494D33 1814127F10 2745454539 3C4A494931 4121110907 ' +
    '3649494936 464949291E 0000140000 0040340000 0008142241 1414141414 0041221408 0201590906 ' +
    '3E415D594E 7C1211127C 7F49494936 3E41414122 7F4141413E 7F49494941 7F09090901 3E41415173 ' +
    '7F0808087F 00417F4100 2040413F01 7F08142241 7F40404040 7F021C027F 7F0408107F 3E4141413E ' +
    '7F09090906 3E4151215E 7F09192946 2649494932 03017F0103 3F4040403F 1F2040201F 3F4038403F ' +
    '6314081463 0304780403 6159494D43 007F414141 0204081020 004141417F 0402010204 4040404040 ' +
    '0003070800 2054547840 7F28444438 3844444428 384444287F 3854545418 00087E0902 18A4A49C78 ' +
    '7F08040478 00447D4000 2040403D00 7F10284400 00417F4000 7C04780478 7C08040478 3844444438 ' +
    'FC18242418 18242418FC 7C08040408 4854545424 04043F4424 3C4040207C 1C2040201C 3C4030403C ' +
    '4428102844 4C9090907C 4464544C44').split(' ').map(h => h.match(/../g).map(b => parseInt(b, 16)));
  function glyph(ch) {
    if (ch === ' ') return [0, 0, 0];
    if (ch === '°') return [2, 5, 2];
    const g = (FONT[ch.charCodeAt(0) - 32] || FONT[31]).slice();
    while (g.length > 1 && !g[0]) g.shift();
    while (g.length > 1 && !g[g.length - 1]) g.pop();
    return g;
  }
  const textWidth = s => [...s].reduce((w, ch) => w + glyph(ch).length + 1, -1);

  // ----------------------------------------------------------- big numerals
  // 15x27, 4px stroke, rounded corners, drawn as strokes with cut-outs.
  const DW = 15, DH = 27;
  function digit(f, d, x, y) {
    const box = (yy, h) => { f.round(x, yy, DW, h, 5); f.round(x + 4, yy + 4, DW - 8, h - 8, 2, 0); };
    const mid = y + 11;
    switch (d) {
      case '0': box(y, DH); break;
      case '1': f.rect(x + 6, y, 4, DH); f.rect(x + 3, y + 3, 3, 4); f.set(x + 5, y + 2); f.set(x + 5, y + 1); f.set(x + 4, y + 2); f.rect(x + 2, y + 23, 12, 4); break;
      case '2': box(y, 15); box(mid, 16); f.rect(x, y + 6, 4, 5, 0); f.rect(x + 11, y + 15, 4, 8, 0); f.rect(x, y + 23, DW, 4);
        f.rect(x + 4, mid, 8, 4); f.set(x + 4, y + 10, 0); f.set(x + 10, y + 15, 0); f.set(x + 10, y + 22, 0); break;
      case '3': box(y, 15); box(mid, 16); f.rect(x, y + 6, 4, 15, 0); f.rect(x, y + 11, 4, 4, 0); f.set(x + 4, y + 10, 0); f.set(x + 4, y + 15, 0); break;
      case '4': f.rect(x, y, 4, 17); f.rect(x, y + 15, DW, 4); f.rect(x + 9, y + 7, 4, 20); break;
      case '5': box(mid - 1, 17); f.rect(x, y + 15, 4, 6, 0); f.rect(x, y, 4, 14); f.rect(x, y, DW - 1, 4); break;
      case '6': box(y, DH); f.rect(x + 11, y + 6, 4, 6, 0); box(mid - 1, 17); f.rect(x, y + 6, 4, 12); break;
      case '7': f.rect(x, y, DW, 4); f.rect(x + 11, y + 4, 4, 4);
        for (let j = 0; j < 19; j++) f.rect(x + 11 - Math.min(6, Math.floor(j / 2)), y + 8 + j, 4, 1); break;
      case '8': box(y, 15); box(mid, 16); break;
      case '9': box(y, DH); f.rect(x, y + 16, 4, 5, 0); box(y, 17); f.rect(x + 11, y + 6, 4, 14); break;
    }
  }
  function bigTime(f, str, x, y, colon = true) {
    digit(f, str[0], x, y); digit(f, str[1], x + 18, y);
    if (colon) { f.round(x + 36, y + 7, 4, 4, 1); f.round(x + 36, y + 17, 4, 4, 1); }
    digit(f, str[3], x + 43, y); digit(f, str[4], x + 61, y);
  }

  // ---------------------------------------------------------------- sprout
  // Left halves only; mirrored around the true centre so it stays symmetric.
  const mirror = rows => rows.map(r => r + [...r].reverse().join(''));
  const SPROUT = {
    calm: mirror([
      '...........', '..#####....', '.########..', '.##..#####.', '.#####..###', '..######.##',
      '....###...#', '..........#', '..........#', '..........#', '.........##', '......#####']),
    perky: mirror([
      '.###.......', '.#####.....', '.##.###....', '.###.###...', '..###.###..', '..####.##..',
      '....#####.#', '......###.#', '..........#', '..........#', '.........##', '......#####']),
    droop: mirror([
      '...........', '...........', '...........', '......####.', '....#######', '...####.###',
      '..###.###.#', '..##.###..#', '..#####...#', '..###.....#', '.........##', '......#####']),
    bud: mirror([
      '...........', '...........', '..........#', '.........##', '........###', '........#.#',
      '........#.#', '........###', '.........##', '..........#', '.........##', '......#####']),
    heart: mirror([
      '......###..', '.....#####.', '.....######', '.....######', '......#####', '.......####',
      '........###', '.........##', '...###....#', '...#####..#', '.....######', '......#####']),
    seed: mirror([
      '...........', '...........', '...........', '...........', '...........', '...........',
      '...........', '...........', '...........', '...........', '.........##', '......#####'])
  };
  function sprout(f, name, cx, lean) {
    SPROUT[name].forEach((row, j) => {
      const s = j < 7 ? lean : 0;                          // leaves sway, roots stay put
      f.art([row], cx - 11 + s, 3 + j);
    });
  }

  // ---------------------------------------------------------------- mouths
  const MOUTH = {
    smile: ['##........##', '##........##', '.##......##.', '..########..', '...######...'],
    grin:  ['##############', '##############', '.############.', '.####....####.', '..##......##..', '...########...', '.....####.....'],
    oh:    ['..####..', '.######.', '##....##', '##....##', '##....##', '##....##', '.######.', '..####..'],
    small: ['.####.', '##..##', '##..##', '.####.'],
    frown: ['...######...', '..########..', '.##......##.', '##........##'],
    tongue:['############', '############', '......#..#..', '......#..#..', '.......##...'],
    breath:['.##.', '####', '.##.']
  };
  const MINI_MOUTH = {
    smile: ['#....#', '##..##', '.####.'], grin: ['########', '.######.', '..####..'],
    oh: ['.##.', '#..#', '#..#', '.##.'], small: ['.##.', '#..#', '.##.'],
    frown: ['.####.', '##..##', '#....#'], tongue: ['######', '...##.'], breath: ['##', '##']
  };

  const HEART = mirror([
    '...#####...', '.########..', '.#########.', '###########', '###########', '###########', '###########',
    '.##########', '.##########', '..#########', '...########', '....#######', '.....######', '......#####',
    '.......####', '........###', '.........##', '..........#']);

  // ----------------------------------------------------------------- moods
  // w/h: eye size. top: how far the upper lid drops (0-1). slant: lid tilt,
  // - is worried. cheek: how far the cheek pushes up (0-1). pupil: big when
  // content, small when startled.
  const base = { w: 24, h: 26, top: 0, slant: 0, cheek: 0, mouth: 'smile', sprout: 'calm', blush: true, pupil: [14, 18] };
  const MOODS = {
    calm:      { ...base },
    happy:     { ...base, w: 26, h: 24, cheek: 0.62, mouth: 'grin', sprout: 'perky' },
    curious:   { ...base, mouth: 'small', tilt: 1, blush: false },
    surprised: { ...base, w: 26, h: 28, mouth: 'oh', sprout: 'perky', blush: false, pupil: [8, 10] },
    love:      { ...base, eyes: 'heart', sprout: 'heart' },
    sad:       { ...base, h: 24, top: 0.16, slant: -0.36, mouth: 'frown', sprout: 'droop', blush: false, pupil: [12, 14] },
    focused:   { ...base, top: 0.24, slant: 0.1, mouth: 'tongue', blush: false, pupil: [12, 14] },
    asleep:    { ...base, eyes: 'closed', mouth: 'breath', sprout: 'bud' }
  };

  // One eye. side is -1 (left) or +1 (right). open 0-1 squashes it for blinks.
  function eye(f, cx, cy, side, m, open, look, mini) {
    const w = m.w, h = Math.max(mini ? 2 : 4, Math.round(m.h * open / 2) * 2);
    const x0 = Math.round(cx - w / 2), y0 = Math.round(cy - h / 2);
    for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
      if (!inRound(i, j, w, h, mini ? 4 : 10)) continue;
      const dx = (i + 0.5 - w / 2) * side;                  // + is outward
      if (open > 0.5 && (m.top || m.slant) && j < m.top * h - dx * m.slant) continue;
      if (m.cheek && open > 0.5) {                          // cheek: a big soft disc from below
        const r = w * 0.62, yc = h * (1 - m.cheek) + r;
        if ((i + 0.5 - w / 2) ** 2 + (j + 0.5 - yc) ** 2 < r * r) continue;
      }
      f.set(x0 + i, y0 + j);
    }
    if (open < 0.75 || m.cheek) return;
    const lid = m.top * h;
    if (mini) {
      const px = cx + look.x * 2, py = cy + lid / 2 + look.y;
      f.round(px - 3, py - 4, 6, 8, 3, 0); f.rect(px, py - 3, 2, 2);
      return;
    }
    const [pw, ph] = m.pupil;
    const px = Math.round(cx - pw / 2 + look.x * 0.4), py = Math.round(cy - ph / 2 + lid / 2 + look.y);
    f.round(px, py, pw, ph, 7, 0);
    if (pw < 10) { f.rect(px + pw - 5, py + 2, 3, 3); return; }
    f.disc(px + pw - 5.5, py + 4.5, 2.6);                   // the glint keeps it alive
    if (pw > 12) f.rect(px + 3, py + ph - 6, 2, 2);
  }
  function closedEye(f, cx, cy, w, depth, thick) {
    for (let i = 0; i < w; i++) {
      const u = (i + 0.5 - w / 2) / (w / 2);
      f.rect(Math.round(cx - w / 2) + i, Math.round(cy + depth * Math.sqrt(1 - u * u) - depth / 2), 1, thick);
    }
  }

  // ------------------------------------------------------------------ life
  // Idle behaviour is a loop, so it is deterministic and easy to port.
  const LOOKS = [[0, 0], [0, 0], [-5, 0], [-5, 0], [0, 0], [5, -1], [5, -1], [0, 0], [0, 0], [0, 2]];
  const ease = x => x < 0 ? 0 : x > 1 ? 1 : x * x * (3 - 2 * x);
  function gaze(t) {
    const step = 1300, i = Math.floor(t / step), k = ease((t % step) / 160);
    const a = LOOKS[(i + LOOKS.length - 1) % LOOKS.length], b = LOOKS[i % LOOKS.length];
    return { x: Math.round(a[0] + (b[0] - a[0]) * k), y: Math.round(a[1] + (b[1] - a[1]) * k) };
  }
  function blink(t) {
    const p = (t + 1200) % 4100;
    const one = q => q < 0 || q > 210 ? 1 : q < 80 ? 1 - q / 80 : q < 110 ? 0 : (q - 110) / 100;
    return Math.min(one(p - 3500), Math.floor(t / 4100) % 3 === 2 ? one(p - 3780) : 1);
  }
  const wave = (t, period) => Math.sin(t / period * 2 * Math.PI);

  // ------------------------------------------------------------------ face
  function face(f, name, t, opt = {}) {
    const m = { ...MOODS[name] }, mini = !!opt.mini;
    const cx = mini ? 21 : 64;
    const look = opt.look || (name === 'calm' ? gaze(t) : name === 'focused' ? { x: 0, y: 1 } : { x: 0, y: 0 });
    const open = Math.min(opt.open ?? 1, name === 'surprised' || opt.noBlink ? 1 : blink(t));
    const bob = name === 'happy' ? Math.round(Math.abs(wave(t, 900)) * -2) + 1 : name === 'asleep' ? Math.round(wave(t, 3600) * 0.9) : 0;
    const lean = name === 'curious' ? 1 : name === 'calm' ? Math.round(wave(t, 3200) * 0.8) : 0;
    const flap = name === 'happy' && t % 450 > 225;          // happy leaves clap
    sprout(f, flap ? 'calm' : m.sprout, cx, lean);

    const gap = mini ? 9 : 24, ey = (mini ? 35 : 33) + bob + (mini ? Math.sign(look.y) : look.y);
    const ex = mini ? Math.sign(look.x) : look.x;
    for (const side of [-1, 1]) {
      const e = { ...m };
      let dy = 0;
      if (m.tilt) { dy = side * -2; if (side < 0) { e.w -= 4; e.h -= 6; e.pupil = [12, 14]; } }
      if (mini) { e.w = 10; e.h = Math.round(e.h * 0.27) * 2; }
      const x = cx + side * gap + ex, y = ey + dy;
      if (m.eyes === 'closed') closedEye(f, x, y + (mini ? 1 : 3), mini ? 10 : 22, mini ? 3 : 7, mini ? 2 : 3);
      else if (m.eyes === 'heart' && open > 0.5) {
        const beat = (t % 1000) < 140 ? -1 : 0;
        f.art(HEART, x - 11, y - 9 + beat);
        f.disc(x - 5.5, y - 4.5 + beat, 1.6, 1.6, 0);
      } else eye(f, x, y, side, e, open, look, mini);
    }
    // blush: a checkerboard reads as grey on a 1-bit panel
    if (m.blush && !mini) for (const side of [-1, 1])
      for (let j = 0; j < 4; j++) for (let i = 0; i < 10; i++)
        if ((i + j) % 2 === 0 && inRound(i, j, 10, 4, 2)) f.set(cx + side * 45 - 5 + i, 48 + j + bob);
    if (opt.mouth !== false) {
      let art = (mini ? MINI_MOUTH : MOUTH)[m.mouth];
      if (name === 'asleep' && !mini && wave(t, 3600) > 0) art = MOUTH.small;
      const my = (mini ? 47 : 54) - Math.floor(art.length / 2) + bob;
      f.art(art, cx - art[0].length / 2 + (mini ? 0 : Math.round(look.x / 3)), my);
    }
    if (!mini) accents(f, name, t);
  }

  function accents(f, name, t) {
    if (name === 'curious') f.text('?', 98, 1 + Math.round(wave(t, 1600)), 2);
    if (name === 'surprised') for (const x of [94, 100]) { f.round(x, 1, 3, 8, 1); f.rect(x, 11, 3, 3); }
    if (name === 'asleep') for (let i = 0; i < 3; i++) {
      const p = (t / 3600 + i / 3) % 1;
      const s = p > 0.45 ? 2 : 1;
      f.text('z', Math.round(80 + p * 38), Math.round(9 - p * 14) - (s - 1) * 2, s);
    }
    if (name === 'love') [[92, 0], [30, 0.5]].forEach(([x, o]) => {
      const p = (t / 2000 + o) % 1;
      if (p < 0.8) f.art(['.##.##.', '#######', '#######', '.#####.', '..###..', '...#...'], x + Math.round(wave(t, 1400)), Math.round(10 - p * 12));
    });
    if (name === 'sad') {                                   // one tear: wells up, then falls
      const p = (t % 2600) / 2600, y = 45 + Math.round(Math.max(0, p - 0.35) * 18);
      if (p > 0.1) f.art(['..##..', '..##..', '.####.', '.#.###', '.#####', '..###.'].slice(p < 0.2 ? 3 : 0), 99, y);
    }
  }

  // --------------------------------------------------------------- screens
  const PX = 49, PW = 76;                                   // content panel
  const label = (f, s) => f.text(s, PX, 5);
  const DATA = { time: '13:25', date: 'Tue 22 Dec', temp: '-3', sky: 'snow', left: '18:42', done: 0.25, round: '2/4', note: ['Time for a', 'stretch?'] };

  function cloud(f, x, y) {
    for (const [c, g] of [[1, 0], [0, 2]]) {
      f.disc(x + 8.5, y + 11.5, 7.5 - g, 7.5 - g, c); f.disc(x + 16.5, y + 8.5, 8.5 - g, 8.5 - g, c);
      f.disc(x + 22.5, y + 13.5, 5.5 - g, 5.5 - g, c); f.rect(x + 8 , y + 12 + g, 15, 7 - 2 * g, c);
    }
  }
  function sky(f, kind, x, y, t) {
    if (kind === 'sun') {
      f.disc(x + 13.5, y + 13.5, 6.6);
      const o = Math.floor(t / 500) % 2;
      for (let a = 0; a < 8; a++) for (let r = 9.5 + o; r <= 12.5 + (a % 2 ? 0 : 1); r += 0.5)
        f.rect(Math.round(x + 13 + Math.cos(a * Math.PI / 4) * r), Math.round(y + 13 + Math.sin(a * Math.PI / 4) * r), 2, 2);
      return;
    }
    cloud(f, x, y + (kind === 'cloud' ? 4 : 0));
    if (kind === 'cloud') return;
    for (let i = 0; i < 3; i++) {
      const p = Math.floor((t / (kind === 'rain' ? 90 : 260) + i * 3) % 8), dx = x + 6 + i * 7, dy = y + 20 + p;
      if (kind === 'rain') { f.set(dx + 1, dy); f.set(dx + 1, dy + 1); f.set(dx, dy + 2); f.set(dx, dy + 3); }
      else f.art(['.#.', '###', '.#.'], dx + (p >> 2 & 1), dy);
    }
  }
  const SKY_MOOD = { sun: 'happy', cloud: 'calm', rain: 'calm', snow: 'calm' };

  const SKY_NAME = { sun: 'Sunny', cloud: 'Cloudy', rain: 'Rain', snow: 'Snow' };

  const SCREENS = {
    clock(f, t, d) {
      face(f, 'calm', t, { mini: true });
      label(f, d.date);
      bigTime(f, d.time, PX, 20, t % 1000 < 600);
      f.text(`${d.temp}° ${SKY_NAME[d.sky]}`, PX, 54);
    },
    weather(f, t, d) {
      const cold = d.sky === 'snow' && t % 1800 < 500 ? Math.floor(t / 60) % 2 : 0;   // shiver
      face(f, SKY_MOOD[d.sky], t, { mini: true, look: { x: cold, y: d.sky === 'rain' ? -1 : 0 } });
      label(f, 'Outside');
      sky(f, d.sky, PX, 20, t);
      const n = d.temp.replace('-', '');                    // right edge matches the clock
      let x = PX + PW - 2 - n.length * 18 - (n.length < 2 ? 10 : 0);
      if (d.temp[0] === '-') f.rect(x - (n[0] === '1' ? 5 : 7), 32, 5, 3);
      for (const c of n) { digit(f, c, x, 20); x += 18; }
      f.art(['.##.', '#..#', '#..#', '.##.'], x - 2, 20);
      f.text(SKY_NAME[d.sky], PX, 54);
    },
    focus(f, t, d) {
      face(f, 'focused', t, { mini: true });
      label(f, 'Focus');
      f.text(d.round, PX + PW - textWidth(d.round), 5);
      bigTime(f, d.left, PX, 20, true);
      f.round(PX, 54, PW, 7, 3); f.round(PX + 1, 55, PW - 2, 5, 2, 0);
      f.round(PX + 2, 56, Math.max(3, Math.round((PW - 4) * d.done)), 3, 1);
    },
    message(f, t, d) {
      face(f, 'happy', t, { mini: true });
      label(f, 'Hey!');
      f.round(PX, 20, PW, 36, 5); f.round(PX + 1, 21, PW - 2, 34, 4, 0);
      f.rect(PX, 33, 1, 7, 0);
      for (let i = 0; i < 4; i++) { f.set(PX - 1 - i, 33 + i); f.set(PX - 1 - i, 39 - i); }
      const y0 = 38 - (d.note.length * 10 - 3) / 2;
      let budget = Math.floor(t / 55);                       // types itself in
      d.note.forEach((line, i) => { f.text(line.slice(0, Math.max(0, budget)), PX + 7, Math.round(y0) + i * 11 - 1); budget -= line.length; });
    }
  };

  // Seed, bud, sprout, then the eyes open.
  function boot(f, t) {
    const s = t < 500 ? 'seed' : t < 1000 ? 'bud' : 'calm';
    if (t < 1500) { sprout(f, s, 64, 0); return; }
    const open = ease((t - 1500) / 350);
    face(f, t > 2300 ? 'happy' : 'calm', t, { open, look: { x: 0, y: 0 }, mouth: t > 1900, noBlink: true });
  }

  // Changing mood is a blink: shut on the old face, open on the new one.
  const CUT = 110, OPEN = 170;
  function render(name, t, o = {}) {
    const f = new Frame(), d = { ...DATA, ...o.data };
    const draw = (n, tt, open) => {
      if (n === 'boot') boot(f, tt);
      else if (SCREENS[n]) SCREENS[n](f, tt, d);
      else face(f, n, tt, { open, noBlink: open < 1 });
    };
    const since = o.since ?? Infinity;
    if (o.from && since < CUT) draw(o.from, t, 1 - since / CUT);
    else draw(name, o.local ?? t, o.from ? ease((since - CUT) / OPEN) : 1);
    return f;
  }

  const api = { W, H, render, MOODS: Object.keys(MOODS), SCREENS: Object.keys(SCREENS), SKIES: Object.keys(SKY_MOOD), Frame, digit, sky, textWidth };
  if (typeof module !== 'undefined') module.exports = api; else root.Companion = api;
})(this);
