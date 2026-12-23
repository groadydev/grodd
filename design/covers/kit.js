// A small drawing kit for covers of 44 by 44 pixels that are on or off. A colour goes
// from 0 (dark) to 1 (lit); .25, .5 and .75 are dots.
const N = 44, DOTS = [[0, 2], [3, 1]];
const FONT = {
  A: '.#.#.#####.##.#', B: '##.#.###.#.###.', C: '.###..#..#...##', D: '##.#.##.##.###.', E: '####..##.#..###', F: '####..##.#..#..', G: '.###..#.##.#.##', H: '#.##.#####.##.#',
  I: '###.#..#..#.###', J: '..#..#..##.#.#.', K: '#.##.###.#.##.#', L: '#..#..#..#..###', M: '#.########.##.#', N: '##.#.##.##.##.#', O: '####.##.##.####', P: '####.#####..#..', Q: '####.##.####..#', R: '##.#.###.#.##.#',
  S: '.###...#...###.', T: '###.#..#..#..#.', U: '#.##.##.##.####', V: '#.##.##.##.#.#.', W: '#.##.########.#', X: '#.##.#.#.#.##.#', Y: '#.##.#.#..#..#.', Z: '###..#.#.#..###',
  0: '####.##.##.####', 1: '.#.##..#..#.###', 2: '##...#.#.#..###', 3: '##...#.#...###.', 4: '#.##.####..#..#', 5: '####..##...###.', 6: '.###..####.####', 7: '###..#.#..#..#.', 8: '####.#####.####', 9: '####.####..###.',
  '.': '.............#.', '&': '.#.#.#.#.#.#.##', '?': '##...#.#.....#.', '!': '.#..#..#.....#.', '-': '......###......', "'": '.#..#..........',
};
const KENT = ['#.............#..', '#.............#..', '#..#.##..###.###.', '#.#.#..#.#..#.#..', '##..####.#..#.#..', '#.#.#....#..#.#..', '#..#.###.#..#.##.'];

class Cover {
  constructor() { this.px = new Uint8Array(N * N); }
  dot(x, y, c) {
    x = Math.floor(x); y = Math.floor(y);
    if (x >= 0 && y >= 0 && x < N && y < N) this.px[y * N + x] = +(c >= 1 || c > (DOTS[y & 1][x & 1] + 0.5) / 4);
    return this;
  }
  /** Every pixel whose middle fits. */
  where(fn, c) { for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) if (fn(x + 0.5, y + 0.5)) this.dot(x, y, typeof c === 'function' ? c(x + 0.5, y + 0.5) : c); return this; }
  fill(c) { return this.where(() => true, c); }
  /** Rectangle, oval, ring, polygon, and a line through points. */
  r(x, y, w, h, c) { return this.where((u, v) => u > x && u < x + w && v > y && v < y + h, c); }
  box(x, y, w, h, c) { return this.r(x, y, w, 1, c).r(x, y + h - 1, w, 1, c).r(x, y, 1, h, c).r(x + w - 1, y, 1, h, c); }
  o(x, y, a, b, c) { return this.where((u, v) => ((u - x) / a) ** 2 + ((v - y) / b) ** 2 < 1, c); }
  ring(x, y, a, b, c, w = 1) { return this.where((u, v) => ((u - x) / a) ** 2 + ((v - y) / b) ** 2 < 1 && ((u - x) / (a - w)) ** 2 + ((v - y) / (b - w)) ** 2 >= 1, c); }
  p(q, c) {
    return this.where((u, v) => {
      let inside = false;
      for (let i = 0, j = q.length - 2; i < q.length; j = i, i += 2) if (q[i + 1] > v !== q[j + 1] > v && u < (q[j] - q[i]) * (v - q[i + 1]) / (q[j + 1] - q[i + 1]) + q[i]) inside = !inside;
      return inside;
    }, c);
  }
  l(q, c, w = 0) {
    for (let i = 0; i + 3 < q.length; i += 2) {
      const [a, b, x, y] = q.slice(i, i + 4), n = Math.ceil(Math.max(Math.abs(x - a), Math.abs(y - b))) * 2 || 1;
      for (let k = 0; k <= n; k++) { const u = a + (x - a) * k / n, v = b + (y - b) * k / n; if (w) this.o(Math.floor(u) + 0.5, Math.floor(v) + 0.5, w, w, c); else this.dot(u, v, c); }
    }
    return this;
  }
  /** The same through points, but smooth. */
  curve(q, c, w) {
    const n = q.length / 2, at = i => { i = Math.max(0, Math.min(n - 1, i)); return [q[2 * i], q[2 * i + 1]]; }, out = [];
    for (let i = 0; i < n - 1; i++) for (let t = 0; t < 1; t += .1) {
      const [a, b, d, e] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
      for (const k of [0, 1]) out.push(.5 * (2 * b[k] + (d[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * d[k] - e[k]) * t * t + (3 * b[k] - a[k] - 3 * d[k] + e[k]) * t ** 3));
    }
    return this.l([...out, ...q.slice(-2)], c, w);
  }
  /** Rays around a point. */
  rays(x, y, from, to, n, c, turn = 0, w = 0) { for (let i = 0; i < n; i++) { const a = (i + turn) / n * 2 * Math.PI, s = Math.sin(a), k = Math.cos(a), f = (r, t) => typeof r === 'function' ? r(t) : r; this.l([x + s * f(from, a), y - k * f(from, a), x + s * f(to, a), y - k * f(to, a)], c, w); } return this; }
  /** Letters of 3 by 5. */
  t(text, x, y, c) {
    for (const ch of text) {
      const bare = { Å: 'A', Ä: 'A', Ö: 'O' }[ch] || ch;
      [...(FONT[bare] || '')].forEach((b, i) => { if (b === '#') this.dot(x + i % 3, y + Math.floor(i / 3), c); });
      if (ch === 'Å') this.dot(x + 1, y - 2, c);
      if (ch === 'Ä' || ch === 'Ö') { this.dot(x, y - 2, c); this.dot(x + 2, y - 2, c); }
      x += ch === ' ' ? 2 : 4;
    }
    return this;
  }
  /** Placed by hand: # is dark, o is lit, anything else is left alone. */
  art(rows, x, y, flip) { rows.forEach((r, j) => [...r].forEach((ch, i) => { if (ch === '#' || ch === 'o') this.dot(x + (flip ? r.length - 1 - i : i), y + j, +(ch === 'o')); })); return this; }
  kent(x, y, c) { KENT.forEach((r, j) => [...r].forEach((ch, i) => { if (ch === '#') this.dot(x + i, y + j, c); })); return this; }
  /** Handwriting nobody can read at this size. */
  scribble(x, y, w, c, h = 1.6) { const q = []; for (let i = 0; i <= w; i++) q.push(x + i, y + Math.sin(i * 2.1 + y) * h * (0.6 + 0.4 * Math.sin(i * 0.9 + x))); return this.l(q, c); }
  /** A plain face; hair and clothes are up to the one who draws it. */
  face(x, y, a, b, o = {}) {
    const dark = o.ink ?? 0, turn = o.turn || 0, e = a * 0.46, m = Math.round(x + turn), w = Math.max(2, Math.round(a * 0.42)), at = Math.round(y - b * 0.12);
    this.o(x, y, a, b, o.skin ?? 1);
    for (const s of [-1, 1]) {
      const l = s < 0 ? Math.round(m - e - w / 2) : 2 * m - Math.round(m - e - w / 2) - w;
      this.r(l, at, w, a > 6 ? 2 : 1, dark);
      if (a > 6) { this.r(l - (s < 0 ? 1 : 0), at - 2, w + 1, 1, dark); if (o.eyes) this.dot(l + (s < 0 ? w - 1 : 0), at, 1); }
    }
    if (a > 5) this.r(m - 1, Math.round(y + b * 0.28), 2, 1, dark);
    const u = Math.max(1, Math.round(a * 0.36)), v = Math.round(y + b * 0.56);
    if (o.smile) this.r(m - u - 1, v - 1, 1, 1, dark).r(m + u, v - 1, 1, 1, dark).r(m - u, v, 2 * u, 1, dark).r(m - u + 1, v + 1, 2 * u - 2, 1, dark);
    else this.r(m - u, v, 2 * u, 1, dark);
    return this;
  }
  /** The bear from the early albums. */
  bear(x, y) {
    for (const s of [-7, 7]) this.o(x + s, y - 5, 4.4, 4.4, 0).o(x + s, y - 5, 3.4, 3.4, 1).o(x + s, y - 5, 1.6, 1.6, 0);
    return this.o(x, y, 10, 8.4, 0).o(x, y, 9, 7.4, 1).r(x - 5, y - 2, 2, 2, 0).r(x + 3, y - 2, 2, 2, 0)
      .o(x, y + 3.6, 5, 3.6, 0).o(x, y + 3.6, 4.2, 2.8, 1).r(x - 1, y + 2, 2, 1, 0).r(x - 2, y + 4, 4, 1, 0);
  }
  hex() { return Array.from({ length: N }, (_, y) => { let v = 0n; for (let x = 0; x < N; x++) if (this.px[y * N + x]) v |= 1n << BigInt(x); return v.toString(16).padStart(11, '0'); }); }
}
module.exports = { Cover, N };
