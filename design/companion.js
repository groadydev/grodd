/* Grodd, a desktop companion: the screen design, as code.
 *
 * Every frame is a 128x64, 1-bit image. This file is the source of truth:
 * the preview page and the PNGs in images/ are both generated from it.
 *
 * Layout rule: rows 0-15 hold the sprout, labels and accents.
 *              rows 16-63 hold the face or the screen's content.
 *              Only the Minecraft helmet reaches across.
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
  function sprout(f, name, cx, lean, y = 3) {
    SPROUT[name].forEach((row, j) => {
      const s = j < 7 ? lean : 0;                          // leaves sway, roots stay put
      f.art([row], cx - 11 + s, y + j);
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
    smirk: ['............##', '...........###', '############..', '###########...'],
    block: ['##........##', '##........##', '############', '############'],
    breath:['.##.', '####', '.##.'],
    poise: ['##..........##', '.############.', '...########...'],
    flat:  ['############', '############'],
    teeth: ['################', '#..#..#..#..#..#', '#..#..#..#..#..#', '################', '#..#..#..#..#..#', '#..#..#..#..#..#', '################'],
    manic: mirror(['##........', '##########', '.##.###.##', '.##.###.##', '..#.###.##', '...#######']),
    fangs: mirror(['###########', '.###.###.##', '..#...#...#', '#...#...#..', '##.###.###.', '.##########'])
  };
  const MINI_MOUTH = {
    smile: ['#....#', '##..##', '.####.'], grin: ['########', '.######.', '..####..'],
    oh: ['.##.', '#..#', '#..#', '.##.'], small: ['.##.', '#..#', '.##.'], smirk: ['.....#', '#####.'],
    frown: ['.####.', '##..##', '#....#'], tongue: ['######', '...##.'], breath: ['##', '##'],
    poise: ['#....#', '.####.'], flat: ['######'], teeth: ['########', '#.#..#.#', '########'],
    manic: ['########', '#.#..#.#', '.######.'], fangs: ['########', '.#.##.#.', '#.#..#.#', '########']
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
      if (!inRound(i, j, w, h, m.corner ?? (mini ? 4 : 10))) continue;
      const dx = (i + 0.5 - w / 2) * side;                  // + is outward
      if (open > 0.5 && (m.top || m.slant) && j < m.top * h - dx * m.slant) continue;
      if (m.cheek && open > 0.5) {                          // cheek: a big soft disc from below
        const r = w * 0.62, yc = h * (1 - m.cheek) + r;
        if ((i + 0.5 - w / 2) ** 2 + (j + 0.5 - yc) ** 2 < r * r) continue;
      }
      f.set(x0 + i, y0 + j);
    }
    if ((open < 0.75 && !(m.corner && h >= 10)) || m.cheek) return;
    const lid = m.top * h;
    if (mini) {
      const px = cx + look.x * 2, py = cy + lid / 2 + look.y;
      f.round(px - 3, py - 4, 6, 8, 3, 0); f.rect(px, py - 3, 2, 2);
      return;
    }
    const pw = m.pupil[0], ph = m.corner ? Math.min(m.pupil[1], h - 6) : m.pupil[1];
    const px = Math.round(cx - pw / 2 + look.x * 0.4), py = Math.round(cy - ph / 2 + lid / 2 + look.y);
    f.round(px, py, pw, ph, m.corner ? 0 : 7, 0);
    if (pw < 10) { f.rect(px + pw - 5, py + 2, 3, 3); return; }
    if (m.corner) { f.rect(px + pw - 6, py + 2, 4, 4); return; }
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
    const m = { ...MOODS[name], ...opt.wear }, mini = !!opt.mini;
    const cx = opt.at ?? (mini ? 21 : 64);
    const look = opt.look || (name === 'calm' ? gaze(t) : name === 'focused' ? { x: 0, y: 1 } : { x: 0, y: 0 });
    const open = Math.min(opt.open ?? 1, name === 'surprised' || opt.noBlink ? 1 : blink(t));
    const bob = name === 'happy' ? Math.round(Math.abs(wave(t, 900)) * -2) + 1 : name === 'asleep' ? Math.round(wave(t, 3600) * 0.9) : opt.dy ?? 0;
    const lean = name === 'curious' ? 1 : name === 'calm' ? Math.round(wave(t, 3200) * 0.8) : 0;
    const flap = name === 'happy' && t % 450 > 225;          // happy leaves clap
    if (!opt.outfit) sprout(f, flap ? 'calm' : m.sprout, cx, lean);   // hidden under a helmet

    const gap = opt.gap ?? (mini ? 9 : 24), ey = (mini ? 35 : 33) + bob + (mini ? Math.sign(look.y) : look.y);
    const ex = mini ? Math.sign(look.x) : look.x;
    for (const side of [-1, 1]) {
      const e = { ...m };
      let dy = 0;
      if (m.tilt) { dy = side * -2; if (side < 0) { e.w -= 4; e.h -= 6; e.pupil = [12, 14]; } }
      if (mini) { e.w = m.mw || 10; e.h = Math.round(e.h * 0.27) * 2; }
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

  // --------------------------------------------------------------- outfits
  // What the companion wears for a game. Each one is the calm face plus props.
  const STAR = ['...#...', '...#...', '#######', '.#####.', '..###..', '.##.##.', '.#...#.'];
  const PISTOL = [
    '.##....................##.', '##########################', '#........................#', '#.#.#.#..................#',
    '#.#.#.#..........#########', '##########################', '.#################........', '.########..#....#.........',
    '..#######...#...#.........', '..#######....###..........', '.########.................', '.#######..................',
    '.#######..................', '########..................', '#######...................', '#######...................'];

  // The diamond helmet and pickaxe, one character per Minecraft pixel. The
  // helmet is solid. In the pickaxe, B is the bright metal, D its dark edge,
  // H the handle and L the handle's lit side.
  const HELMET = ['########', '########', '########', '#..##..#', '...##...'];
  const PICKAXE = [
    '....DDDDD....', '...DBBBBBDHH.', '....DDDDBBHH.', '........HBBD.', '.......LHDBBD', '......HLH.DBD', '.....HLH..DBD',
    '....HLH...DBD', '...HLH....DBD', '..HLH......D.', '.HLH.........', 'HLH..........', 'HH...........'];
  // Colour becomes texture: solid or checkered.
  function shade(f, tone, x, y, w, h) {
    for (let j = 0; j < h; j++) for (let i = 0; i < w; i++)
      if ('BL'.includes(tone) || (x + i + y + j) % 2 === 0) f.set(x + i, y + j);
  }
  function helmet(f, x, top = [1, 6, 11, 16, 23], tall = [5, 5, 5, 7, 7], w = 9) {
    HELMET.forEach((row, r) => [...row].forEach((ch, c) => { if (ch === '#') f.rect(x + c * w, top[r], w, tall[r]); }));
  }
  function pickaxe(f, x, y) {
    PICKAXE.forEach((row, r) => [...row].forEach((tone, c) => {
      if (tone !== '.') shade(f, tone, x + c * 3, y + r * 3, 3, 3);
    }));
  }

  // The wanted level, in the top strip. It fills from the right, like in
  // GTA. Unlit stars are dots.
  // null means nobody is telling us the level, so nothing is drawn.
  const MAX_STARS = { cyberpunk: 5, gta: 6 };
  function stars(f, game, level, step = 9) {
    if (level == null) return;
    const n = MAX_STARS[game];
    for (let i = 0; i < n; i++) {
      const x = 127 - (n - i) * step + step - 7;
      if (i >= n - level) f.art(STAR, x, 4); else f.rect(x + 3, 7, 1, 1);
    }
  }

  function aviators(f, cx, y0, t, opaque) {
    const put = (x, y, c = 1) => { if (y < H) f.set(x, y, c); };   // they can fall out of view
    // Aviators: straight brow bar, teardrop lenses, a glint that sweeps across.
    const lens = (i, j) => {                               // i outward 0-37, j down 0-24
      const drop = j / 24, r = 18 * Math.sqrt(Math.max(0, 1 - Math.max(0, drop - 0.3) ** 2 / 0.52));
      const mid = 19 + drop * 3;
      return j >= 0 && j <= 24 && Math.abs(i + 0.5 - mid) <= r - (j < 2 ? 2 - j : 0);
    };
    const sweep = (t % 3400) / 3400 * 150 - 30;
    for (const side of [-1, 1]) for (let j = 0; j <= 24; j++) for (let i = -1; i < 44; i++) {
      if (!lens(i, j)) continue;
      const x = side < 0 ? cx - 4 - i : cx + 3 + i;
      const edge = !lens(i - 2, j) || !lens(i + 2, j) || !lens(i, j - 2) || !lens(i, j + 2);
      const d = x + j - sweep, still = x - (side < 0 ? 20 : 67) + j;
      if (edge || (d > 0 && d < 5) || (still > 13 && still < 16) || (still > 18 && still < 20)) put(x, y0 + j);
      else if (opaque) put(x, y0 + j, 0);
    }
    for (let i = 0; i < 32; i++) { put(cx - 8 + i % 16, y0 + (i >> 4)); if (i % 16 < 14) put(cx - 7 + i % 16, y0 + 6 + (i >> 4)); }
  }
  function beard(f, cx, dead) {
    // Beard: a grey jaw, a solid moustache and chin, and a crooked smile.
    for (let y = 44; y < 64; y++) for (let x = cx - 34; x < cx + 34; x++) {
      const u = (x + 0.5 - cx) / 34, v = (y - 38) / 25;
      if (u * u + v * v > 1 || y < 47 + 3 * Math.cos(u * 3) - (Math.abs(u) > 0.62 ? 6 : 0)) continue;
      const solid = Math.abs(u) < 0.34 && y > 58;
      if (solid || (x + y) % 2 === 0) f.set(x, y);
    }
    f.art(mirror(['.......####.', '...#########', '.###########', '#######.....', '###.........']), cx - 12, 48);
    f.rect(cx - 9, 53, 18, 5, 0);
    if (dead) { f.rect(cx - 6, 55, 12, 2); return; }
    f.rect(cx - 6, 55, 11, 2); f.rect(cx + 5, 54, 3, 2);
  }

  // Moves everything below the top strip up, to free the bottom line.
  function lift(f, n) {
    f.px.copyWithin(16 * W, (16 + n) * W);
    f.px.fill(0, (H - n) * W);
  }

  // GTA 6's Criminal Profile: calm and collected at first, worse at every step.
  // shots: how many per volley, every: ms between volleys.
  const PROFILES = [
    { name: 'Professional', silencer: true, wear: { top: 0.36, slant: 0, pupil: [12, 14], mouth: 'poise' } },
    { name: 'Hardened', wear: { top: 0.34, slant: 0.2, pupil: [12, 14], mouth: 'flat' } },
    { name: 'Violent', shots: 1, every: 2400, blood: 5, wear: { top: 0.32, slant: 0.45, pupil: [10, 12], mouth: 'teeth' } },
    { name: 'Psycho', shots: 3, every: 2000, blood: 9, wear: { h: 28, top: 0.08, slant: 0.3, pupil: [8, 10], tilt: 1, mouth: 'manic' } },
    { name: 'Irredeemable', shots: 1, every: 400, blood: 14, fire: true, wear: { top: 0.3, slant: 0.7, cheek: 0.01, mouth: 'fangs' } }
  ];
  const BLOOD = [[79, 45, 3], [4, 27, 3], [84, 24, 1], [9, 50, 1], [77, 51, 1], [2, 37, 2], [82, 19, 2], [5, 43, 3], [87, 28, 1],
    [38, 21, 3], [79, 33, 2], [47, 27, 1], [11, 21, 2], [1, 51, 2]];
  const DROP = ['.#.', '###', '###', '.#.'];
  // The sprout burns: two frames, and the mirrored pair, make four.
  const FIRE = [
    ['.......#.......', '.......##......', '..#....##......', '..##..####...#.', '..##..#####.##.', '.####.#####.##.', '.#############.',
      '.######.######.', '.#####...#####.', '.####..#..####.', '..###.###.###..', '...##.###.##...'],
    ['.....#.........', '.....##....#...', '.....###...##..', '.#...###...##..', '.##.#####.###..', '.##.#####.####.', '.#############.',
      '.######.######.', '.####....#####.', '.####.##..####.', '..###.###.###..', '...##.###.##...']];
  function fire(f, cx, t) {
    const n = Math.floor(t / 130) % 4, art = FIRE[n % 2];
    f.art(n < 2 ? art : art.map(r => [...r].reverse().join('')), cx - 7, 3);
  }
  const FLASH = ['.#...#.', '..#.#..', '#..#..#', '.#####.', '#..#..#', '..#.#..', '.#...#.'];
  function menace(f, t, open, p) {
    const twitch = p.fire ? (Math.floor(t / 90) % 2) : p.wear.tilt && t % 1700 < 240 ? Math.floor(t / 60) % 2 * 2 - 1 : 0;
    const cx = 44 + twitch, q = p.shots ? t % p.every : Infinity, shot = q < p.shots * 330 && q % 330 < 80;
    const bob = Math.round(wave(t, 2400) * 0.9), gx = shot ? 90 : 93, gy = 32 + bob - (shot ? 1 : 0);
    if (p.fire) fire(f, cx, t);
    face(f, 'calm', t, { open, at: cx, gap: 20, outfit: p.fire, look: { x: 2, y: 0 }, wear: { w: 22, blush: false, ...p.wear } });
    for (const [x, y, r] of BLOOD.slice(0, p.blood || 0)) r > 2 ? f.art(DROP, x, y) : f.rect(x, y, r, r);
    f.art(PISTOL, gx, gy);
    f.round(gx - 4, gy + 9, 13, 12, 5, 0); f.round(gx - 3, gy + 10, 11, 10, 4);
    for (const y of [13, 16]) f.rect(gx + 3, gy + y, 5, 1, 0);
    if (p.silencer) f.rect(gx + 26, gy + 1, 8, 4);
    if (shot) f.art(FLASH, gx + 28, gy);
  }

  const OUTFITS = {
    minecraft(f, t, open) {
      const cx = 40, st = t % 1100;                           // wind up, strike, rest
      const k = st < 450 ? -ease(st / 450) : st < 540 ? -1 + 2 * (st - 450) / 90 : 1 - ease((st - 700) / 300);
      const hit = st > 540 && st < 900;
      helmet(f, cx - 36);
      face(f, 'calm', t, { open, at: cx, gap: 18, outfit: true, look: { x: hit ? 1 : 0, y: 1 }, wear: { w: 16, h: 20, pupil: [12, 14], corner: 2, blush: false, mouth: 'block' } });
      pickaxe(f, Math.round(84 + k * 3), Math.round(20 + k * 3));
      if (hit) { const p = (st - 540) / 360; [[-6, 3], [3, -7], [7, 1]].forEach(([x, y]) => f.rect(118 + x * p, 53 + y * p + 6 * p * p, 2, 2)); }
    },
    cyberpunk(f, t, open, wanted, raised) {
      const cx = 64, y0 = 20;
      stars(f, 'cyberpunk', wanted);
      sprout(f, 'calm', cx, Math.round(wave(t, 3200) * 0.8));
      if (raised) { beard(f, cx); lift(f, 10); aviators(f, cx, 16, t, true); }   // closer together
      else { aviators(f, cx, y0, t); beard(f, cx); }
      glitch(f, t);
    },
    gta(f, t, open, wanted, raised, profile) {
      if (PROFILES[profile]) {
        menace(f, t, open, PROFILES[profile]);
        stars(f, 'gta', wanted);
        if (raised) lift(f, 3);
        return;
      }
      const cx = 44, bob = Math.round(wave(t, 2400) * 0.9);
      face(f, 'calm', t, { open, at: cx, gap: 20, look: { x: 2, y: 0 }, wear: { top: 0.3, w: 22, pupil: [12, 14], blush: false, mouth: 'smirk' } });
      stars(f, 'gta', wanted);
      f.art(PISTOL, 94, 32 + bob);
      f.round(90, 41 + bob, 13, 12, 5, 0); f.round(91, 42 + bob, 11, 10, 4);   // the hand
      for (const y of [45, 48]) f.rect(97, y + bob, 5, 1, 0);
      if (raised) lift(f, 3);
    }
  };
  // Night City interference: for a moment, bands of the picture slip sideways.
  function glitch(f, t) {
    const p = t % 4200;
    if (p >= 3900 && Math.floor(p / 60) % 2 === 0) tear(f, Math.floor(p / 60));
  }
  function tear(f, seed) {
    const src = f.px.slice();
    for (let y = 16; y < H; y++) {
      const s = [0, 4, 0, -5, 0, 3][(Math.floor(y / 5) + seed) % 6];
      for (let x = 0; x < W; x++) f.px[y * W + x] = src[y * W + ((x - s + W) % W)];
    }
  }

  // ------------------------------------------------------------------ acts
  // What it does with its hands and head: nodding to music, and playing along
  // in a game that has no outfit of its own.
  const NOTES = [['...##', '...##', '...#.', '...#.', '.###.', '####.', '.##..'],
    ['..######', '..#....#', '..#....#', '..#....#', '###..###', '###..###']];
  // Looks for some artists and albums. Each is a picture of the whole screen that
  // moves with the head, plus what a glint may light up and what stands still.
  const GREY = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
  const tone = (x, y, k) => k * 16 > GREY[y & 3][x & 3] + 0.5;   // k from 0 dark to 1 lit
  const rough = (x, y) => { const v = Math.sin(x * 12.9898 + y * 78.233) * 43758.5453; return v - Math.floor(v); };
  const hair = rows => mirror(rows).map((r, y) => r.replace(/x/g, (_, x) => (x + y) % 2 ? '#' : '.'));
  // A moustache, hair down to the chin, and the smile between them.
  const GOATEE = hair(['.......####.', '...########.', '..########..', '.xxx........', '.xxx........', '.xxx.##.....', '.xxx..######', '.xxxx...####', '..xxx.......',
    '..xxxxxxxxxx', '...xxxxxxxxx', '....xxxx####', '.....xxx####', '.......#####']);
  const THIN = hair(['......###...', '...#####....', '..##........', '..x.........', '..x.........', '..x..##.....', '..x...######', '..x.....####', '..xx........',
    '...xx.......', '....xx...xxx', '.....xxx####', '.......x####']);
  const SHORT = hair(['.......####.', '...########.', '..###.......', '.xxx..##....', '.xxx...#####', '.xxx........', '..xxxx......', '..xxxxxxxxxx', '...xxxxx####', '.....x######', '.......#####']);
  // Fills in every point where fn says so. u is how far it is from the middle, on a
  // head that is 37 wide on either side. SLIM makes that 26 on the display.
  const SLIM = 37 / 26;
  const each = (f, y0, y1, fn, c = 1) => { for (let y = y0; y < y1; y++) for (let x = 0; x < W; x++) if (fn(Math.abs(x + 0.5 - 64) * SLIM, y, x)) f.set(x, y, c); };
  const arch = (d, r, p) => Math.max(0, 1 - Math.abs(d / r) ** p) ** (1 / p);
  // Glasses: a frame, and lenses cut out of it. `inside` says what shows in a lens.
  function glasses(f, g, y0, frame, lens, inside) {
    each(f, y0, y0 + 18, (u, y, x) => frame(u, y - y0) && (!lens(u, y - y0) || inside(x, y - y0)));
    each(g, y0, y0 + 18, (u, y) => frame(u, y - y0) && lens(u, y - y0));
  }
  const streaks = (x, j) => { const v = x - (x < 64 ? 46 : 70) + j; return (v > 8 && v < 11) || v === 13; };
  const wraparound = (f, g) => glasses(f, g, 27,
    (u, j) => j >= 2.5 * (u / 40) ** 2 && u < 40 && j < Math.max(6, 13 * arch(u - 17, u < 17 ? 17 : 27, 2)),
    (u, j) => u > 5 && u < 31 && j >= 2.5 * (u / 40) ** 2 + 2 && j < 11 * arch(u - 17, u < 17 ? 12.5 : 15, 2), streaks);
  const shield = (f, g) => glasses(f, g, 26,
    (u, j) => u < 40 && j < (u < 3 ? 6 : Math.max(u > 30 ? 6 : 0, 17 * arch(u - 19, 18, 2.6))),
    (u, j) => u > 3 && u < 35 && j > 3 && j < 15.5 * arch(u - 19, 16, 2.6), streaks);
  const shutters = (f, g) => glasses(f, g, 26,
    (u, j) => (u < 40 && j > 2 && j < 6) || j < 17 * arch(u - 19, 17, 4) && j >= 8 - 8 * arch(u - 19, 17, 5),
    (u, j) => u > 4.5 && u < 33.5 && j > 1 && j < 15 * arch(u - 19, 15, 4), (x, j) => j % 3 === 1);
  const square = (f, g) => glasses(f, g, 26,
    (u, j) => (u < 40 && j > 2 && j < 6) || Math.hypot(0, j) < 17 && Math.abs((u - 18) / 15.5) ** 3 + Math.abs((j - 8) / 8.6) ** 3 < 1,
    (u, j) => Math.abs((u - 18) / 12.5) ** 3 + Math.abs((j - 8.5) / 6) ** 3 < 1, (x, j) => tone(x, j, (j - 8) / 9));
  // A beard along the jaw. dense says how much hair there is at (u, y).
  function jaw(f, dense, ragged) {
    each(f, 40, 59, (u, y, x) => {
      const low = 36 + 23 * arch(u, 37, 2.2) - (ragged ? 3 * rough(x >> 1, 7) : 0), high = u < 15 ? 43 + (u / 15) ** 2 * 2 : 45 - (u - 15) * 0.35;
      return y < low && y >= high && tone(x, y, dense(u, y, x));
    });
    each(f, 47, 54, (u, y) => (u / 15) ** 2 + ((y - 50) / 3.6) ** 2 < 1, 0);
    f.art(MOUTH.smile.slice(1), 58, 48);
  }
  // The shape of a head that fits between the headphones.
  const head = (u, y, wide = 37) => y >= 21 && y < 59 && u < (y < 38 ? wide * arch(38 - y, 18, 2.3) : wide * (0.2 + 0.8 * arch(y - 38, 21.8, 2)));
  const MOON = ['....###...', '..###.....', '.###......', '####......', '####......', '####......', '#####....#', '.########.', '..######..', '....##....'];
  const LOOK = {
    kanye:  { eyes: 1, draw: f => f.art(GOATEE, 52, 44) },
    ye:     { draw: (f, g) => { wraparound(f, g); f.art(GOATEE, 52, 44); } },
    dropout:{ eyes: 1, draw: f => f.art(THIN, 52, 45) },
    late:   { draw: (f, g) => { shield(f, g); f.art(THIN, 52, 45); } },
    graduation: { draw: (f, g) => { shutters(f, g); f.art(GOATEE, 52, 44); } },
    heartbreak: { draw: (f, g) => { jaw(f, u => 1.15 - u / 34); square(f, g); } },
    fantasy: { calm: 1, draw(f, g, s) {
      square(f, g); f.art(SHORT, 52, 43);
      const top = u => 53 + Math.max(0, u - 15) ** 1.25 * 0.075, lapel = (u, y) => u - 15 + (y - 55) * 0.9;
      each(s, 50, 64, (u, y, x) => u > 14 && u < 62 && y >= top(u) && (y < top(u) + 1.5 || tone(x, y, 0.2) || Math.abs(lapel(u, y) - 9) < 0.8));
      each(s, 56, 64, (u, y) => u < 15 - (y - 56) * 0.9 && !(u < (y < 59 ? 3.5 - (y - 56) * 0.6 : 2 + (y - 59) * 0.5)) && Math.abs(u - 6 - (y - 56) * 0.2) > 0.6);
      s.art(['#.#', '###'], 86, 61);
    } },
    yeezus: { bare: 1, draw(f, g) {
      each(f, 21, 59, (u, y, x) => {
        if (!head(u, y)) return false;
        if (!head(u + 1.5, y) || !head(u, y - 1)) return true;
        const dx = x + 0.5 - 64, dy = y - 44, r = Math.hypot(dx, dy * 1.15), ring = Math.floor(r / 4.6);
        if (r > 23) return rough(x >> 1, y >> 1) > 0.42 && (x + y * 2) % 5 > 0;     // small stones
        const n = Math.max(1, Math.round(ring * 5)), a = (Math.atan2(dy, dx) / 6.2832 + 1) * n + ring * 0.5;
        return r < 2.6 || (r % 4.6 > 1.5 && ring > 0 && a % 1 > 0.27);              // rings of big ones
      });
      each(g, 21, 59, (u, y) => head(u, y));
    } },
    pablo:  { eyes: 1, bare: 1, cap: 1, draw(f) {
      jaw(f, (u, y, x) => (u < 22 ? 1.1 : 2.1 - u / 22) - 0.45 * rough(x, y), true);
      const crown = (u, y) => y >= 2 && y < 20 && u < 33 * arch(20 - y, 18.5, 2.8), peak = u => (u / 29) ** 2 * 2.5;
      each(f, 2, 20, (u, y, x) => crown(u, y) && (!crown(u + 2, y) || !crown(u, y - 2) || tone(x, y, 0.2) || Math.abs(u - 13 * arch(20 - y, 18.5, 2)) < 0.6));
      each(f, 13, 24, (u, y) => u < 30 && y >= 15 + peak(u), 0);                 // a shadow around the peak
      each(f, 16, 24, (u, y) => u < 29 && y >= 16.5 + peak(u) && y < 20 + peak(u) * 0.8);
    } },
    donda:  { bare: 1, draw(f) {
      each(f, 21, 59, (u, y, x) => {
        if (!head(u, y)) return false;
        if (!head(u + 1.5, y) || !head(u, y - 1.5)) return true;
        const dx = x + 0.5 - 64, dip = (a, b, rx, ry) => Math.max(0, 1 - ((u - a) / rx) ** 2 - ((y - b) / ry) ** 2);
        const k = 0.52 - dx / 150 - ((y - 36) / 60) ** 2 - 0.5 * dip(15, 37, 11, 6) + 0.35 * dip(0, 41, 4, 9) - 0.35 * dip(0, 51.5, 10, 2.2) - 0.25 * (u / 37) ** 4;
        return tone(x, y, k);
      });
    } },
    vultures: { bare: 1, draw(f, g) {
      const holes = [[3.5, 27, 1.2, 1.2], [10, 28, 1.2, 1.2], [10.5, 36, 6.3, 4.6], [2.5, 44.5, 1, 1.6], [4, 49, 1.2, 1.2], [4, 52.5, 1.2, 1.2], [4, 56, 1.2, 1.2], [9, 48, 1.2, 1.2], [9, 51.5, 1.2, 1.2], [9, 55, 1.2, 1.2], [16.5, 46, 1.2, 1.2]];
      each(f, 21, 59, (v, y) => { const u = v / SLIM; return head(u, y, 23) && !holes.some(([a, b, rx, ry]) => ((u - a) / rx) ** 2 + ((y + 0.5 - b) / ry) ** 2 < 1); });
      each(f, 34, 38, v => v / SLIM > 22 && v / SLIM < 28);
      for (const x of [51, 72]) f.rect(x, 34, 5, 4);
    } },
    drake:  { eyes: 1, lids: 1, calm: 1, draw(f, g, s) {
      jaw(f, (u, y, x) => (u < 30 ? 1.1 : 1.1 - (u - 30) / 9) - (rough(x, y) > 0.93 ? 0.6 : 0));
      each(f, 23, 28, (u, y) => u > 6 && u < 34 && y >= 24.5 - (u - 6) * 0.05 + Math.max(0, u - 25) * 0.25 && y < 27.3 - (u - 6) * 0.05);
      each(s, 50, 64, (u, y) => u > 13 && u < 38 && Math.abs(y - 65.5 + (u / 38) ** 2 * 13) < 1.1 && Math.floor(u) % 3 > 0);
    } },
    cudi:   { draw(f, g, s) {
      const ring = r => (u, j) => Math.hypot(u / SLIM - 12, j - 8.5) < r;
      glasses(f, g, 25, (u, j) => ring(10.4)(u, j) || (j > 5 && j < 8 && (u < 4 || (u > 30 && u < 40))), ring(8.2), streaks);
      f.art(GOATEE, 52, 44);
      s.art(MOON, 110, 24); s.set(107, 21, 1); s.set(122, 40, 1);
    } },
    gambino:{ eyes: 1, bare: 1, cap: 1, draw(f) {
      jaw(f, (u, y, x) => 1.15 - u / 60 - 0.5 * rough(x, y), true);
      each(f, 1, 36, (v, y, x) => { const u = v / SLIM; return u < 34 * arch(30 - y, 29.5, 2.4) && (y < 21 - (u / 24) ** 4 * 3 || u > 25.5) && y < 26 && (rough(x >> 1, y >> 1) > 0.36 || u > 34 * arch(30 - y, 29.5, 2.4) - 1); });
    } },
    ocean:  { eyes: 1, bare: 1, cap: 1, lids: 1, draw(f) {
      jaw(f, (u, y) => y < 47 && u < 14 ? 0.75 : 0.28);
      const crown = (u, y) => u < 25 * arch(22 - y, 18, 2.6);
      each(f, 4, 22, (v, y, x) => { const u = v / SLIM; return crown(u, y) && (y < 14 ? rough(x, y) > 0.12 : y === 16 || y === 21 || (y > 16 && (x + y) % 6 < 3)); });
      each(f, 28, 30, v => v / SLIM > 4 && v / SLIM < 24);                       // eyelids
    } }
  };
  // The same looks for the small face next to the clock and the notes.
  const MINI_GOATEE = hair(['...####', '.######', '.##....', 'xx..#..', 'xx..##.', 'xx...##', 'xxx....', '.xxxxxx', '..xxx##', '...x###']);
  const MINI_THIN = hair(['...###.', '.###...', '.x.....', '.x..#..', '.x..##.', '.x...##', '.xx....', '..xx...', '...xx##', '....x##']);
  const eachMini = (f, y0, y1, fn, c = 1) => { for (let y = y0; y < y1; y++) for (let x = 0; x < 42; x++) if (fn(Math.abs(x + 0.5 - 21), y, x)) f.set(x, y, c); };
  function miniGlasses(f, g, frame, lens, inside) {
    eachMini(f, 28, 41, (u, y, x) => frame(u, y - 28) && (!lens(u, y - 28) || inside(x, y - 28)));
    eachMini(g, 28, 41, (u, y) => frame(u, y - 28) && lens(u, y - 28));
  }
  const miniStreak = (x, j) => { const v = x - (x < 21 ? 7 : 24) + j; return v > 7 && v < 10; };
  const miniSquare = (f, g) => miniGlasses(f, g,
    (u, j) => (u < 20 && j > 1 && j < 4) || Math.abs((u - 10) / 8.6) ** 3 + Math.abs((j - 5) / 5.8) ** 3 < 1,
    (u, j) => Math.abs((u - 10) / 6.6) ** 3 + Math.abs((j - 5.4) / 3.9) ** 3 < 1, (x, j) => tone(x, j, (j - 5) / 6));
  const miniShield = (f, g) => miniGlasses(f, g,
    (u, j) => u < 20 && j < (u < 2 ? 3 : Math.max(u > 15 ? 3 : 0, 12 * arch(u - 10, 9.5, 2.6))),
    (u, j) => u > 2 && u < 18 && j > 1 && j < 10.6 * arch(u - 10, 8.2, 2.6), miniStreak);
  function miniJaw(f, dense, ragged) {
    eachMini(f, 38, 56, (u, y, x) => {
      const low = 36 + 19 * arch(u, 19.5, 2.2) - (ragged ? 2.5 * rough(x, 7) : 0), high = u < 8 ? 43 : 43 - (u - 8) * 0.35;
      return y < low && y >= high && tone(x, y, dense(u, y, x));
    });
    eachMini(f, 44, 51, (u, y) => (u / 6) ** 2 + ((y - 47) / 2.7) ** 2 < 1, 0);
    f.art(MINI_MOUTH.smile, 18, 46);
  }
  const miniHead = (u, y, wide = 19) => y >= 18 && y < 56 && u < (y < 34 ? wide * arch(34 - y, 17, 2.3) : wide * (0.2 + 0.8 * arch(y - 34, 22, 2)));
  const MINI = {
    kanye: f => f.art(MINI_GOATEE, 14, 43),
    ye(f, g) {
      miniGlasses(f, g, (u, j) => u < 20 && j >= 1.4 * (u / 20) ** 2 && j < Math.max(4, 9.5 * arch(u - 9, u < 9 ? 9 : 14, 2)),
        (u, j) => u > 3 && u < 16 && j >= 1.4 * (u / 20) ** 2 + 1.5 && j < 7.8 * arch(u - 9, u < 9 ? 6.4 : 7.6, 2), miniStreak);
      MINI.kanye(f);
    },
    dropout: f => f.art(MINI_THIN, 14, 43),
    late(f, g) { miniShield(f, g); MINI.dropout(f); },
    graduation(f, g) {
      miniGlasses(f, g, (u, j) => (u < 20 && j > 1 && j < 4) || j < 12 * arch(u - 10, 8.6, 4),
        (u, j) => u > 2.5 && u < 17.5 && j > 0 && j < 11 * arch(u - 10, 7.4, 4), (x, j) => j % 2 === 0);
      MINI.kanye(f);
    },
    heartbreak(f, g) { miniJaw(f, u => 1.15 - u / 18); miniSquare(f, g); },
    fantasy(f, g) {
      miniSquare(f, g); MINI.kanye(f);
      const top = u => 55 + Math.max(0, u - 6) * 0.22;
      eachMini(f, 54, 64, (u, y, x) => u > 6 && u < 20.6 && y >= top(u) && (y < top(u) + 1 || tone(x, y, 0.2) || Math.abs(u - 11 + (y - 56) * 0.7) < 0.6));
      eachMini(f, 55, 64, (u, y) => u < 7 - (y - 55) * 0.6 && u > (y < 57 ? 2 : 1));
    },
    yeezus(f, g) {
      eachMini(f, 18, 56, (u, y, x) => {
        if (!miniHead(u, y)) return false;
        if (!miniHead(u + 1.2, y) || !miniHead(u, y - 1)) return true;
        const dx = x + 0.5 - 21, dy = y - 41, r = Math.hypot(dx, dy), ring = Math.floor(r / 3.8);
        if (r > 15) return rough(x, y >> 1) > 0.45;
        const n = Math.max(1, ring * 5), a = (Math.atan2(dy, dx) / 6.2832 + 1) * n + ring * 0.5;
        return r < 1.8 || (r % 3.8 > 1.4 && ring > 0 && a % 1 > 0.3);
      });
      eachMini(g, 18, 56, (u, y) => miniHead(u, y));
    },
    pablo(f) {
      miniJaw(f, (u, y, x) => (u < 11 ? 1.1 : 2.1 - u / 11) - 0.45 * rough(x, y), true);
      const crown = (u, y) => y >= 5 && y < 23 && u < 17.5 * arch(23 - y, 18.5, 2.8), peak = u => (u / 16) ** 2 * 2;
      eachMini(f, 5, 23, (u, y, x) => crown(u, y) && (!crown(u + 1.5, y) || !crown(u, y - 1.5) || tone(x, y, 0.2) || Math.abs(u - 7 * arch(23 - y, 18.5, 2)) < 0.6));
      f.rect(19, 4, 4, 1);
      eachMini(f, 17, 27, (u, y) => u < 17 && y >= 19 + peak(u), 0);
      eachMini(f, 19, 27, (u, y) => u < 16 && y >= 20 + peak(u) && y < 23 + peak(u) * 0.8);
      f.rect(0, 15, 42, 1, 0);
    },
    donda: f => eachMini(f, 18, 56, (u, y, x) => {
      if (!miniHead(u, y)) return false;
      if (!miniHead(u + 1.2, y) || !miniHead(u, y - 1.2)) return true;
      const dip = (a, b, rx, ry) => Math.max(0, 1 - ((u - a) / rx) ** 2 - ((y - b) / ry) ** 2);
      return tone(x, y, 0.55 - (x - 20.5) / 80 - ((y - 34) / 50) ** 2 - 0.55 * dip(8.5, 34, 6, 4) + 0.4 * dip(0, 39, 2.5, 7) - 0.4 * dip(0, 47.5, 6, 1.8));
    }),
    vultures(f) {
      const holes = [[7.5, 34, 4.8, 3.4], [2.5, 25, 0.8, 0.8], [7.5, 26, 0.8, 0.8], [1.5, 40, 0.8, 1.2], [11.5, 42, 0.8, 0.8], [2.5, 45, 0.8, 0.8], [2.5, 48, 0.8, 0.8], [2.5, 51, 0.8, 0.8], [6.5, 44, 0.8, 0.8], [6.5, 47, 0.8, 0.8], [6.5, 50, 0.8, 0.8]];
      eachMini(f, 18, 56, (u, y) => miniHead(u, y, 17) && !holes.some(([a, b, rx, ry]) => ((u - a) / rx) ** 2 + ((y - b) / ry) ** 2 < 1));
      for (const x of [12, 27]) f.rect(x, 33, 3, 3);
    },
    drake(f) {
      miniJaw(f, (u, y, x) => (u < 16 ? 1.1 : 1.1 - (u - 16) / 6) - (rough(x, y) > 0.93 ? 0.6 : 0));
      eachMini(f, 17, 31, (u, y, x) => u < 18.5 * arch(31 - y, 14.5, 2.6) && (y < 23 || (u > 16 && tone(x, y, 1 - (y - 23) / 8))) && (y === 22 || tone(x, y, 0.8)));
      eachMini(f, 24, 27, (u, y) => u > 3 && u < 16 && y >= (u > 13 ? 25 : 24) && y < 26);
      eachMini(f, 50, 64, (u, y) => u > 6 && u < 20 && Math.abs(y - 65 + (u / 20) ** 2 * 11) < 0.9 && Math.floor(u) % 3 > 0);
    },
    cudi(f, g) {
      const ring = r => (u, j) => Math.hypot(u - 9.5, j - 6) < r;
      miniGlasses(f, g, (u, j) => ring(6.9)(u, j) || (j > 3 && j < 6 && (u < 3 || (u > 15 && u < 20))), ring(5.2), miniStreak);
      MINI.kanye(f);
      f.art(['..##', '.##.', '##..', '##..', '###.', '.###'], 36, 4);
    },
    gambino(f) {
      miniJaw(f, (u, y, x) => 1.15 - u / 40 - 0.5 * rough(x, y), true);
      eachMini(f, 3, 34, (u, y, x) => u < 20.5 * arch(34 - y, 31, 2.5) && u > 17.5 * arch(34 - y, 10, 3) && (rough(x, y >> 1) > 0.36 || u > 20.5 * arch(34 - y, 31, 2.5) - 1));
      f.rect(0, 15, 42, 1, 0);
    },
    ocean(f) {
      miniJaw(f, (u, y) => y < 45 && u < 8 ? 0.75 : 0.28);
      eachMini(f, 7, 25, (u, y, x) => u < 18.5 * arch(25 - y, 18, 2.6) && (y < 17 ? rough(x, y) > 0.12 : y === 19 || y === 24 || (y > 19 && (x + y) % 6 < 3)));
      f.rect(0, 15, 42, 1, 0);
    }
  };
  for (const k in LOOK) {
    const l = LOOK[k]; for (const p of ['lit', 'glass', 'still', 'mini', 'miniGlass']) l[p] = new Frame();
    l.draw(l.lit, l.glass, l.still); MINI[k](l.mini, l.miniGlass);
  }
  // The small face, in the look that goes with the music.
  function miniFace(f, name, t, d, opt = {}) {
    const look = LOOK[d.look];
    if (!look) return face(f, name, t, { ...opt, mini: true });
    if (look.eyes) face(f, name, t, { ...opt, mini: true, mouth: false, outfit: !!look.bare });
    else if (!look.bare) sprout(f, 'calm', 21, 0);
    const sweep = (t % 3400) / 3400 * 150 - 3;
    for (let y = 0; y < H; y++) for (let x = 0; x < 42; x++) {
      const i = y * W + x, s = x + y - sweep;
      if (look.mini.px[i] || (look.miniGlass.px[i] && s > 0 && s < 5)) f.set(x, y);
    }
  }
  // Draws a look n lower, with the same glint as on the aviators.
  function dress(f, look, n, t) {
    const sweep = (t % 3400) / 3400 * 150 - 3;
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const d = x + y - sweep;
      if (look.still.px[y * W + x]) f.set(x, y);
      if (y + n < H && (look.lit.px[y * W + x] || (look.glass.px[y * W + x] && d > 0 && d < 5))) f.set(x, y + n);
    }
    if (look.cap) f.rect(0, 15, W, 1, 0);                    // the two colours of the panel meet here
  }
  // How far the head is down: all the way on the beat, up in between. Without a
  // known beat it only sways a little.
  function nod(t, d) {
    const period = d.period || 1400, p = ((d.period ? d.beat : t) % period) / period;
    const k = p < 0.35 ? 1 - ease(p / 0.35) : p > 0.8 ? ease((p - 0.8) / 0.2) : 0;
    return Math.round(k * (d.period ? 5 : 2));
  }
  const PAD_PATH = [[0, 0], [2, 0], [2, -1], [0, 0], [-2, 0], [-2, 1], [0, 1], [0, -1]];
  function paw(f, x, y, w, h) { f.round(x - 1, y - 1, w + 2, h + 2, 5, 0); f.round(x, y, w, h, 4); }
  const ACTS = {
    music(f, t, open, d) {
      const look = LOOK[d.look], n = nod(t, d) >> (look?.calm ? 1 : 0), y = 16 + n;
      if (!look?.cap) for (let x = 30; x < 98; x++) {                       // the headband
        const u = (x + 0.5 - 64) / 34, top = y + 24 - 24 * Math.sqrt(1 - u * u);
        f.rect(x, Math.round(top), 1, Math.abs(x + 0.5 - 64) > 29 ? 5 : 3);
      }
      if (!look?.bare) sprout(f, n > 2 ? 'perky' : 'calm', 64, 0, n > 2 ? 2 : 1);
      if (!look || look.eyes) face(f, 'calm', t, { open, outfit: true, dy: n + 1, gap: 14, look: { x: 0, y: 0 }, mouth: !look, wear: { w: 20, h: 22, cheek: look?.lids ? 0 : 0.55, top: look?.lids ? 0.3 : 0, blush: false, mouth: 'smile' } });
      if (look) dress(f, look, n, t);
      for (const x of [25, 92]) { f.round(x, 27 + n, 11, 23, 4); f.rect(x === 25 ? 33 : 94, 30 + n, 1, 17, 0); }
      for (const [i, x, o] of [[0, 8, 0], [1, 112, 0.5]]) {  // notes drift up in the corners
        const p = (t / 2600 + o) % 1;
        if (p < 0.8) f.art(NOTES[i], x + Math.round(wave(t, 1300) * 1.5), Math.round(7 - p * 8));
      }
    },
    controller(f, t, open) {
      const i = Math.floor(t / 420), k = ease((t % 420) / 120), at = n => PAD_PATH[(i + n) % PAD_PATH.length];
      const sx = Math.round(at(7)[0] + (at(0)[0] - at(7)[0]) * k), sy = Math.round(at(7)[1] + (at(0)[1] - at(7)[1]) * k);
      const mash = t % 5200 > 3700, tap = Math.floor(t / 110) % 2, x = sx > 0 ? 1 : sx < 0 ? -1 : 0;
      face(f, 'calm', t, { open, dy: -4, gap: 22, look: { x: sx * 2, y: 1 }, mouth: false, wear: { h: 22, top: mash ? 0.26 : 0.1, slant: mash ? 0.22 : 0, pupil: [12, 14], blush: false } });
      f.art(MOUTH[mash ? 'flat' : 'tongue'], 58, mash ? 41 : 39);
      for (const c of [1, 0]) {                               // the outline, then its inside
        const g = c ? 0 : 2;
        f.round(33 + x + g, 46 + g, 62 - 2 * g, 13 - 2 * g, 6 - g, c);
        for (const cx of [40.5, 86.5]) f.disc(cx + x, 55.5, 8 - g, 8 - g, c);
      }
      f.rect(42 + x, 51, 6, 2); f.rect(44 + x, 49, 2, 6);
      f.disc(55.5 + x + sx, 53.5 + sy, 2.5); f.disc(71.5 + x - sx, 53.5 - sy, 2.5);
      [[82, 48], [85, 51], [82, 54], [79, 51]].forEach(([bx, by], b) => { if (!mash || (b + tap) % 2) f.rect(bx + x, by, 2, 2); });
      paw(f, 26 + x, 50 - (mash ? tap : 0), 10, 11); paw(f, 92 + x, 50 - (mash ? 1 - tap : 0), 10, 11);
    },
    keyboard(f, t, open) {
      const step = Math.floor(t / 170), tap = step % 2, aim = t % 4600 > 3300, mx = Math.round(wave(t, 1900) * 3), key = (step * 7) % 24;
      face(f, 'calm', t, { open, dy: -4, gap: 22, look: { x: mx, y: 1 }, mouth: false, wear: { h: 22, top: aim ? 0.26 : 0.1, slant: aim ? 0.22 : 0, pupil: [12, 14], blush: false } });
      f.art(MOUTH[aim ? 'flat' : 'tongue'], 58, aim ? 41 : 39);
      f.round(18, 46, 66, 17, 3); f.round(19, 47, 64, 15, 2, 0);
      for (let r = 0; r < 3; r++) for (let c = 0; c < 8; c++) {
        const x = 22 + c * 7 + r * 2, y = 49 + r * 4;
        if (r * 8 + c === key) f.set(x + 2, y + 1); else f.rect(x, y, 5, 2);
      }
      f.rect(38, 57, 25, 3, 0); f.rect(39, 58, 23, 2);         // the space bar
      paw(f, 28 + [0, 0, 5, 5, 2][Math.floor(t / 510) % 5], 50 + tap, 12, 10);
      f.round(97 + mx, 45, 15, 18, 6); f.round(98 + mx, 46, 13, 16, 5, 0); f.rect(104 + mx, 48, 1, 4);
      if (aim && tap) f.rect(100 + mx, 48, 3, 4);
      paw(f, 99 + mx, 54, 13, 9);
    }
  };

  // --------------------------------------------------------------- screens
  const PX = 49, PW = 76;                                   // content panel
  const label = (f, s) => f.text(s, PX, 5);
  const DATA = { time: '13:25', date: 'Tue 22 Dec', temp: '-3', sky: 'snow', wanted: 3, mission: null, missionAge: Infinity, dead: false, deadAge: Infinity, profile: null, profileAge: Infinity, beat: 0, period: 0, look: '', left: '18:42', done: 0.25, round: '2/4', note: ['Time for a', 'stretch?'] };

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
    if (kind === 'moon') {
      f.disc(x + 13.5, y + 14.5, 10.5); f.disc(x + 18.5, y + 10.5, 9.5, 9.5, 0);
      for (const [i, dx, dy] of [[0, 19, 5], [1, 24, 13]]) if (Math.floor(t / 700) % 3 !== i) f.art(['.#.', '###', '.#.'], x + dx, y + dy);
      return;
    }
    cloud(f, x, y + (kind === 'cloud' ? 4 : 0));
    if (kind === 'cloud') return;
    if (kind === 'fog') {
      const o = [0, 1, 2, 1][Math.floor(t / 600) % 4];
      f.rect(x + 2 + o, y + 22, 21, 2); f.rect(x + 8 - o, y + 26, 21, 2);
      return;
    }
    if (kind === 'storm') {
      if (t % 1600 > 200) f.art(['...###', '..###.', '.#####', '...##.', '..##..', '.##...', '.#....'], x + 11, y + 20);
      return;
    }
    for (let i = 0; i < 3; i++) {
      const p = Math.floor((t / (kind === 'rain' ? 90 : 260) + i * 3) % 8), dx = x + 6 + i * 7, dy = y + 20 + p;
      if (kind === 'rain') { f.set(dx + 1, dy); f.set(dx + 1, dy + 1); f.set(dx, dy + 2); f.set(dx, dy + 3); }
      else f.art(['.#.', '###', '.#.'], dx + (p >> 2 & 1), dy);
    }
  }
  const SKY_MOOD = { sun: 'happy', moon: 'calm', cloud: 'calm', fog: 'calm', rain: 'calm', storm: 'surprised', snow: 'calm' };

  const SKY_NAME = { sun: 'Sunny', moon: 'Clear', cloud: 'Cloudy', fog: 'Fog', rain: 'Rain', storm: 'Storm', snow: 'Snow' };

  const SCREENS = {
    clock(f, t, d) {
      miniFace(f, 'calm', t, d);
      label(f, d.date);
      bigTime(f, d.time, PX, 20, t % 1000 < 600);
      if (d.temp) f.text(`${d.temp}° ${SKY_NAME[d.sky]}`, PX, 54);
    },
    weather(f, t, d) {
      const cold = d.sky === 'snow' && t % 1800 < 500 ? Math.floor(t / 60) % 2 : 0;   // shiver
      miniFace(f, SKY_MOOD[d.sky], t, d, { look: { x: cold, y: d.sky === 'rain' ? -1 : 0 } });
      label(f, 'Outside');
      const n = d.temp.replace('-', '');
      if (n.length < 3) sky(f, d.sky, PX, 20, t);          // three digits need the room                    // right edge matches the clock
      let x = PX + PW - 2 - n.length * 18 - (n.length < 2 ? 10 : 0);
      if (d.temp[0] === '-') f.rect(x - (n[0] === '1' ? 5 : 7), 32, 5, 3);
      for (const c of n) { digit(f, c, x, 20); x += 18; }
      f.art(['.##.', '#..#', '#..#', '.##.'], x - 2, 20);
      f.text(SKY_NAME[d.sky], PX, 54);
    },
    focus(f, t, d) {
      miniFace(f, 'focused', t, d);
      label(f, 'Focus');
      f.text(d.round, PX + PW - textWidth(d.round), 5);
      bigTime(f, d.left, PX, 20, true);
      f.round(PX, 54, PW, 7, 3); f.round(PX + 1, 55, PW - 2, 5, 2, 0);
      f.round(PX + 2, 56, Math.max(3, Math.round((PW - 4) * d.done)), 3, 1);
    },
    message(f, t, d) {
      miniFace(f, 'happy', t, d);
      label(f, 'Hey!');
      bubble(f);
      const note = d.note.slice(0, 3), y0 = 38 - (note.length * 10 - 3) / 2;
      let budget = Math.floor(t / 55);                       // types itself in
      note.forEach((line, i) => { f.text(line.slice(0, Math.max(0, budget)), PX + 7, Math.round(y0) + i * 11 - 1); budget -= line.length; });
    }
  };

  // ---------------------------------------------------------------- speech
  // What it says during a game. Short words are drawn at double size.
  const LINES = {
    cyberpunk: { who: 'Johnny', say: ['Wake up, samurai.', 'We have a city to burn.'] },
    gta: { who: 'Jason', say: ['Okay', 'Cool', 'Yeah'] },
    minecraft: { who: 'Minecraft', random: true, say: [                 // splash texts from the title screen
      'Also try Terraria!', 'Awesome!', '100% pure!', 'Made in Sweden!', 'Punching wood!', 'Never dig down!',
      'Ride the pig!', "That's no moon!", 'Exploding creepers!', 'Buckets of lava!', 'Falling off cliffs!',
      'Spiders everywhere!', 'Now in 3D!', '90% bug free!', 'Call your mother!', 'Random splash!', 'Holy cow, man!',
      'Fat free!', '1% sugar!', 'Pixels!', 'Music by C418!', "It's a game!", 'Full of stars!', 'Wow!',
      'Whoa, dude!', 'Larger than Earth!', 'Take frequent breaks!', 'Try it!', 'Survive!', 'Create!', "Let's danec!"] }
  };
  const TALK = { first: 2500, last: 5000, every: 30000 };   // ms: when it starts, how long, how often
  const BUBBLE = 64;                                        // widest line that fits, in pixels
  function wrap(text) {
    const lines = [''];
    for (const word of text.split(' ')) {
      const i = lines.length - 1, joined = lines[i] ? lines[i] + ' ' + word : word;
      if (textWidth(joined) <= BUBBLE || !lines[i]) lines[i] = joined; else lines.push(word);
    }
    return lines;
  }
  // Random lines step through the list by a prime-friendly stride picked from
  // the seed, so nothing repeats until every line has been used.
  function lineFor(game, turn, seed) {
    const { say, random } = LINES[game], n = say.length;
    return say[random ? (seed + turn * (1 + seed % (n - 1))) % n : turn % n];
  }
  function bubble(f) {
    f.round(PX, 20, PW, 36, 5); f.round(PX + 1, 21, PW - 2, 34, 4, 0);
    f.rect(PX, 33, 1, 7, 0);
    for (let i = 0; i < 4; i++) { f.set(PX - 1 - i, 33 + i); f.set(PX - 1 - i, 39 - i); }
  }

  const SHADES = mirror([
    '.####################', '.#..#.#.........#....', '.#.#.#..........#.###', '.##.#...........#....', '.##.............#....',
    '..##...........##....', '...##.........##.....', '....###.....###......', '......#######........']);
  const SMALL = {
    minecraft(f, t, open, mouth) {
      helmet(f, 5, [8, 13, 18, 23, 28], [5, 5, 5, 5, 5], 4);
      face(f, 'calm', t, { open, mini: true, outfit: true, look: { x: 0, y: 1 }, wear: { mw: 8, mouth: mouth || 'smile' } });
    },
    cyberpunk(f, t, open, mouth, wanted) {
      stars(f, 'cyberpunk', wanted, 8);
      sprout(f, 'calm', 21, 0);
      f.art(SHADES, 0, 28);
      for (let y = 39; y < 55; y++) for (let x = 5; x < 37; x++) {
        const u = (x + 0.5 - 21) / 16, v = (y - 36) / 18;
        if (u * u + v * v <= 1 && y >= 41 - Math.abs(u) * 5 && ((x + y) % 2 === 0 || y > 51)) f.set(x, y);
      }
      f.rect(16, 42, 10, 2); f.rect(14, 43, 14, 2);
      f.rect(16, 45, 10, 5, 0);
      if (mouth) f.art(MINI_MOUTH.small, 18, 46); else f.rect(18, 47, 6, 1);
    },
    gta(f, t, open, mouth, wanted, profile) {
      const p = PROFILES[profile];
      if (p && p.fire) fire(f, 21, t);
      const wear = p ? { top: p.wear.top * 0.6, slant: p.wear.slant, cheek: p.wear.cheek || 0, mouth: p.wear.mouth } : { top: 0.15, mouth: 'smirk' };
      face(f, 'calm', t, { open, mini: true, outfit: p && p.fire, look: { x: 0, y: 0 }, wear: { ...wear, ...(mouth && { mouth }) } });
      stars(f, 'gta', wanted, 8);
    }
  };
  function speak(f, game, t, open, text, wanted, raised, profile, who) {
    const lines = wrap(text), typed = Math.floor(t / 70), talking = typed < text.length && Math.floor(t / 140) % 2 === 0;
    SMALL[game](f, t, open, talking ? 'small' : null, wanted, profile);
    label(f, who || LINES[game].who);
    bubble(f);
    const big = lines.length === 1 && textWidth(text) * 2 <= BUBBLE;
    if (big) f.text(text.slice(0, typed), PX + Math.floor((PW - textWidth(text) * 2) / 2), 31, 2);
    let left = typed;
    if (!big) lines.forEach((line, i) => {
      f.text(line.slice(0, Math.max(0, left)), PX + 6, Math.round(38 - (lines.length * 10 - 3) / 2) + i * 10);
      left -= line.length + 1;
    });
    if (raised) lift(f, 2);
  }
  // --------------------------------------------------------------- mission
  // The current mission: announced when it changes, then always at the bottom
  // right, under the stars. A name too long for the line scrolls.
  const MISSION = { announce: 6000, width: 70, rows: 4, line: 56, hold: 2500, speed: 40 };
  const MISSION_NAME = { cyberpunk: 'Job', gta: 'Job' };    // short, to leave room for the stars
  function missionLines(title) {
    const lines = [], fits = s => textWidth(s) <= MISSION.width;
    const cut = s => { while (!fits(s + '...')) s = s.slice(0, -1); return s.trimEnd() + '...'; };
    for (const word of title.split(/\s+/).filter(Boolean)) {
      const i = lines.length - 1, joined = i < 0 ? word : lines[i] + ' ' + word;
      if (i >= 0 && fits(joined)) lines[i] = joined; else lines.push(fits(word) ? word : cut(word));
    }
    return lines.length > MISSION.rows ? [...lines.slice(0, MISSION.rows - 1), cut(lines.slice(MISSION.rows - 1).join(' '))] : lines;
  }
  function mission(f, name, t, open, d) {
    SMALL[name](f, t, open, null, d.wanted, d.profile);
    label(f, MISSION_NAME[name]);
    const lines = missionLines(d.mission), h = lines.length * 11 - 4, y = Math.round(39 - h / 2);
    const k = ease(t / 300);                                // the bar grows, then the title types in
    f.rect(PX, Math.round(39 - (h / 2 + 3) * k), 2, Math.round((h + 6) * k));
    let left = Math.floor((t - 200) / 35);
    lines.forEach((line, i) => { f.text(line.slice(0, Math.max(0, left)), PX + 6, y + i * 11); left -= line.length; });
  }

  function missionBar(f, title, t) {
    const width = textWidth(title), extra = Math.max(0, width - (W - 2));
    const p = t % (MISSION.hold * 2 + extra * MISSION.speed);   // wait, scroll, wait, start over
    let x = W - 1 - Math.min(width, W - 2) - Math.min(extra, Math.max(0, Math.floor((p - MISSION.hold) / MISSION.speed)));
    for (const ch of title) {
      const g = glyph(ch);
      g.forEach((bits, i) => { if (x + i >= 0 && x + i < W) for (let j = 0; j < 8; j++) if (bits >> j & 1) f.set(x + i, MISSION.line + j); });
      x += g.length + 1;
    }
  }

  // ----------------------------------------------------------------- death
  // Plays once when you die and holds its last picture until you are back.
  function crossEye(f, x, y, r) {
    for (let i = -r; i <= r; i++) { f.rect(x + i - 2, y + i, 4, 1); f.rect(x - i - 2, y + i, 4, 1); }
  }
  function flatline(x) {                                 // height of the pulse at x
    const p = x % 40;
    return x > 78 || p < 14 || p > 27 ? 0 : [0, -2, -3, -2, 0, 3, -12, -5, 7, 3, 0, -2, -3, -1][p - 14];
  }
  const DEATHS = {
    // The picture tears, the aviators fall off, and the pulse goes flat.
    cyberpunk(f, a) {
      if (a < 2400) {
        const fall = Math.max(0, (a - 600) / 600);
        sprout(f, a < 600 ? 'calm' : 'droop', 64, 0);
        beard(f, 64, true);
        if (a >= 600) for (const x of [43, 85]) crossEye(f, x, 31, 6);
        if (fall < 1) aviators(f, 64, 20 + Math.round(44 * fall * fall), 0);
        if (a < 600 || (a > 1500 && a < 1800) || a > 2200) tear(f, Math.floor(a / 60));
        return;
      }
      const t = a - 2400, head = Math.min(127, Math.floor(t / 14));
      sprout(f, 'droop', 64, 0);
      f.text('FLATLINED'.slice(0, Math.floor(t / 90)), 64 - textWidth('FLATLINED'), 20, 2);
      for (let x = 0; x <= head; x++) {
        const y0 = 50 + flatline(Math.max(0, x - 1)), y1 = 50 + flatline(x);
        f.rect(x, Math.min(y0, y1), 1, Math.abs(y1 - y0) + 2);
      }
      if (head < 127 || a % 1000 < 500) f.rect(Math.min(head, 124), 48 + flatline(head), 4, 6);
    },
    // Hit, eyes cross, the gun drops and bounces, then the word slams in.
    gta(f, a) {
      if (a < 2200) {
        const cx = 44 + (a < 300 ? (Math.floor(a / 50) % 2 ? 2 : -2) : 0), hurt = a >= 300;
        sprout(f, hurt ? 'droop' : 'perky', cx, 0);
        for (const side of [-1, 1]) {
          if (hurt) crossEye(f, cx + side * 20, 33, 7);
          else eye(f, cx + side * 20, 33, side, { ...base, w: 22, h: 26, pupil: [8, 10] }, 1, { x: 0, y: 0 });
        }
        if (hurt) f.rect(cx - 7, 54, 14, 2); else f.art(MOUTH.small, cx - 3, 53);
        const p = Math.max(0, a - 300) / 450, land = 48;
        const y = p < 1 ? 32 + (land - 32) * p * p : land - Math.round(5 * Math.max(0, 1 - ((p - 1.4) / 0.4) ** 2));
        f.art(PISTOL, 94, Math.round(y));
        return;
      }
      const t = a - 2200, k = ease(t / 180), shake = t > 180 && t < 480 ? (Math.floor(t / 50) % 2 ? 1 : -1) : 0;
      sprout(f, 'droop', 64, 0);
      const w = textWidth('WASTED') * 3, x = Math.floor(64 - w / 2) + shake;
      const half = Math.round(56 * k);
      f.rect(64 - half, 20, half * 2, 2); f.rect(64 - half, 58, half * 2, 2);
      if (t > 90) f.text('WASTED', x, 29, 3);
    }
  };

  // A game scene: the full outfit, the mission's name, and a spoken line now
  // and then. It blinks between them, like every other change of scene.
  function game(f, name, t, open, seed, d) {
    if (d.dead && DEATHS[name]) { DEATHS[name](f, d.deadAge === Infinity ? 1e6 : d.deadAge); return; }
    const every = d.every ?? TALK.every, p = every ? t % every : Infinity;
    const has = d.mission && MISSION_NAME[name], fresh = has && d.missionAge < MISSION.announce;
    let edges = [Math.abs(p - TALK.first), Math.abs(p - TALK.first - TALK.last)];
    if (fresh) edges = [d.missionAge, MISSION.announce - d.missionAge];
    else if (has) edges.push(d.missionAge - MISSION.announce);
    edges.push(d.profileAge);                               // so does a new profile
    edges.push(d.deadAge);                                  // eyes open again after a death
    const lids = Math.min(open, ...edges.map(e => e / CUT));
    if (fresh) { mission(f, name, d.missionAge, lids, d); return; }
    if (p >= TALK.first && p < TALK.first + TALK.last) speak(f, name, p - TALK.first, lids, d.say || lineFor(name, Math.floor(t / every), seed), d.wanted, has, d.profile, d.who);
    else OUTFITS[name](f, t, lids, d.wanted, has, d.profile);
    if (has) missionBar(f, d.mission, t);
  }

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
      else if (ACTS[n]) ACTS[n](f, tt, open < 1 ? open : blink(tt), d);
      else if (OUTFITS[n]) game(f, n, tt, open < 1 ? open : blink(tt), o.seed ?? 0, d);
      else face(f, n, tt, { open, noBlink: open < 1 });
    };
    const since = o.since ?? Infinity;
    if (o.from && since < CUT) draw(o.from, t, 1 - since / CUT);
    else draw(name, o.local ?? t, o.from ? ease((since - CUT) / OPEN) : 1);
    return f;
  }

  // Raw art and still pictures for tools/firmware-art.js.
  const ART = { FONT, SPROUT, MOUTH, MINI_MOUTH, HEART, STAR, PISTOL, HELMET, PICKAXE, FLASH, FIRE, NOTES, LOOK, DROP, BLOOD, LOOKS, aviators, beard, SMALL, PROFILES };
  const api = { ART, W, H, render, MOODS: Object.keys(MOODS), SCREENS: Object.keys(SCREENS), OUTFITS: Object.keys(OUTFITS), ACTS: Object.keys(ACTS), LINES, TALK, MISSION, DEATHS: Object.keys(DEATHS), missionLines, MAX_STARS, PROFILES: PROFILES.map(p => p.name), BUBBLE, wrap, SKIES: Object.keys(SKY_MOOD), Frame, digit, sky, textWidth };
  if (typeof module !== 'undefined') module.exports = api; else root.Companion = api;
})(this);
