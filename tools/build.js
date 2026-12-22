// Builds index.html (self-contained preview) and images/ from design/.
// Needs Node, plus Python with Pillow for the images.
const fs = require('fs'), path = require('path'), os = require('os');
const { execFileSync } = require('child_process');
const root = path.join(__dirname, '..'), C = require('../design/companion.js');
const read = p => fs.readFileSync(path.join(root, p), 'utf8');

fs.writeFileSync(path.join(root, 'index.html'), read('design/preview.html').replace('/*COMPANION*/', () => read('design/companion.js')));

const bits = (n, t, o) => Array.from(C.render(n, t, o).px).join('');
const cap = s => s[0].toUpperCase() + s.slice(1);
const loop = (n, ms, total, o) => Array.from({ length: total / ms }, (_, i) => bits(n, i * ms, o));
const data = {
  sheets: [
    { name: 'moods', cols: 2, scale: 4, items: C.MOODS.map(m => [cap(m), bits(m, m === 'sad' ? 1000 : 2300)]) },
    { name: 'screens', cols: 2, scale: 4, items: C.SCREENS.map(s => [cap(s), bits(s, 4000)]) }
  ],
  gifs: [{ name: 'wake-up', ms: 50, frames: loop('boot', 50, 4000) }]
};
const tmp = path.join(os.tmpdir(), `companion-${process.pid}.json`);
fs.writeFileSync(tmp, JSON.stringify(data));
try { execFileSync(process.env.PYTHON || 'python', [path.join(__dirname, 'sheet.py'), tmp, path.join(root, 'images')], { stdio: 'inherit' }); }
finally { fs.unlinkSync(tmp); }
