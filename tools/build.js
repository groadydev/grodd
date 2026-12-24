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
    { name: 'themes', cols: 4, scale: 3, items: C.THEMES.map(t => [t.label, bits('calm', 3400, { data: { theme: t.name } })]) },
    { name: 'weather', cols: 4, scale: 3, items: C.WEATHERS.map(w => [w.label, bits('calm', 7410, { data: { air: w.name } })]) },
    { name: 'games', cols: 5, scale: 4, items: C.OUTFITS.map(n => [{ minecraft: 'Minecraft', cyberpunk: 'Cyberpunk 2077', gta: 'GTA', batman: 'Batman', fortnite: 'Fortnite' }[n], bits(n, 2000)]).concat(C.OUTFITS.map(n => ['Speaking', bits(n, 5000)])) },
    { name: 'missions-and-deaths', cols: 3, scale: 4, items: C.DEATHS.filter(n => n !== 'minecraft').flatMap(n => [
      ['On a mission', bits(n, 18500, { data: { mission: n === 'gta' ? 'Mission name' : 'Playing for Time' } })],
      ...[1000, 6000].map(a => ['Dead', bits(n, a, { data: { dead: true, deadAge: a } })])]) },
    { name: 'criminal-profiles', cols: 3, scale: 4, items: C.PROFILES.map((p, i) => [p, bits('gta', 2030, { data: { profile: i, wanted: i + 1 } })]) },
    { name: 'screens', cols: 2, scale: 4, items: C.SCREENS.map(s => [s === 'pc' ? 'PC' : cap(s), bits(s, 4000)]) },
    { name: 'pc', cols: 2, scale: 4, items: [['PC health', 'pc', { pc: { cpu: 41, cpuTemp: 58, gpu: 97, gpuTemp: 71, memory: 48, fps: 144 } }], ['Notification', 'notice', { notice: 'Discord' }], ['In a call', 'call', { call: true }], ['Muted', 'call', { call: true, muted: true }]].map(([name, n, d]) => [name, bits(n, 4000, { data: d })]) },
    { name: 'minecraft', cols: 2, scale: 4, items: [['Day', { health: 20 }], ['Night', { health: 17, night: true }], ['Low health', { health: 4 }], ['Creeper', { health: 14, creeper: true, craftAge: 1500 }], ['Dead', { dead: true, deadAge: 1000, health: 0 }], ['Dead', { dead: true, deadAge: 6000, health: 0 }]].map(([name, d]) => [name, bits('minecraft', 2000, { data: d })]) },
    { name: 'music-and-other-games', cols: 2, scale: 4, items: [['Music', 'music'], ['Music player', 'player'], ['Controller', 'controller'], ['Keyboard and mouse', 'keyboard']].map(([name, n]) => [name, bits(n, n === 'music' ? 9000 : 1300, { data: { ...(['music', 'player'].includes(n) ? C.SONG : {}), beat: 300, period: 600 } })]) }
  ],
  gifs: [{ name: 'music', ms: 50, frames: loop('music', 50, 5200).map((_, i) => bits('music', i * 50, { data: { beat: i * 50, period: 520 } })) }, { name: 'wake-up', ms: 50, frames: loop('boot', 50, 4000) },
    ...C.DEATHS.filter(n => n !== 'minecraft').map(n => ({ name: `death-${n}`, ms: 50, frames: Array.from({ length: 130 }, (_, i) => bits(n, i * 50, { data: { dead: i >= 20, deadAge: i >= 20 ? (i - 20) * 50 : Infinity } })) }))]
};
const tmp = path.join(os.tmpdir(), `companion-${process.pid}.json`);
fs.writeFileSync(tmp, JSON.stringify(data));
try { execFileSync(process.env.PYTHON || 'python', [path.join(__dirname, 'sheet.py'), tmp, path.join(root, 'images')], { stdio: 'inherit' }); }
finally { fs.unlinkSync(tmp); }

// The app's icon: the calm face.
fs.writeFileSync(tmp, JSON.stringify({ icon: bits('calm', 700) }));
try { execFileSync(process.env.PYTHON || 'python', [path.join(__dirname, 'icon.py'), tmp, path.join(root, 'images')], { stdio: 'inherit' }); }
finally { fs.unlinkSync(tmp); }
