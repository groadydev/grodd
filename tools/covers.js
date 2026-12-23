// Draws the covers in design/covers and writes them to app/src/covers.txt.
//
//     node tools/covers.js                 the file for the app
//     node tools/covers.js <picture.pgm>   and all of them in one picture
const fs = require('fs'), path = require('path');
const { Cover, N } = require('../design/covers/kit.js');
const ARTISTS = ['ye', 'gambino', 'travis', 'veronica', 'hakan', 'kent', 'michael'];
const all = [];
for (const artist of ARTISTS) {
  const file = path.join(__dirname, '../design/covers', artist + '.js');
  if (!fs.existsSync(file)) continue;
  for (const [names, draw] of require(file)) { const g = new Cover(); draw(g); all.push({ artist, names, g }); }
}
fs.writeFileSync(path.join(__dirname, '../app/src/covers.txt'), all.map(c => `${c.artist}\t${c.names}\t${c.g.hex().join('')}\n`).join(''));
if (process.argv[2]) {
  const only = process.argv[3], shown = all.filter(c => !only || c.artist === only), cols = 6, w = cols * (N + 4), h = Math.ceil(shown.length / cols) * (N + 4);
  const rows = Array.from({ length: h }, (_, y) => Array.from({ length: w }, (_, x) => {
    const c = shown[Math.floor(y / (N + 4)) * cols + Math.floor(x / (N + 4))], u = x % (N + 4), v = y % (N + 4);
    return c && u < N && v < N ? 2 * c.g.px[v * N + u] : 1;
  }).join(' '));
  fs.writeFileSync(process.argv[2], `P2\n${w} ${h}\n2\n${rows.join('\n')}\n`);
}
console.log(`${all.length} covers`);
