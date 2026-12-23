// Checks that the Pico's drawing code matches the design, pixel for pixel.
// Needs Rust. Run: node tools/firmware-test.js
const path = require('path'), { spawnSync } = require('child_process');
const C = require('../design/companion.js');
const FAR = 2 ** 40, lines = [];

function hash(f) {                                         // FNV-1a over the display's bytes
  let h = 0xcbf29ce484222325n;
  for (let p = 0; p < 8; p++) for (let x = 0; x < 128; x++) {
    let b = 0; for (let j = 0; j < 8; j++) b |= f.px[(p * 8 + j) * 128 + x] << j;
    h = BigInt.asUintN(64, (h ^ BigInt(b)) * 0x100000001b3n);
  }
  return h.toString(16).padStart(16, '0');
}
function add(scene, t, since, o = {}) {
  const d = { wanted: null, dead: false, deadAge: FAR, profile: null, profileAge: FAR, mission: '', missionAge: FAR, every: 30000, who: '', say: '',
    time: '13:25', date: 'Tue 22 Dec', temp: '-3', sky: 'snow', left: '18:42', pct: 25, round: '2/4', note: 'Time for a stretch?', beat: 0, period: 0, ...o.data };
  const f = C.render(scene, t, { from: o.from, since, local: since, seed: o.seed ?? 0, data: { ...d, mission: d.mission || null, done: d.pct / 100, note: C.wrap(d.note) } });
  lines.push([scene, o.from ?? '-', t, since, o.seed ?? 0, d.wanted ?? '-', +d.dead, d.deadAge, d.profile ?? '-', d.profileAge, d.mission, d.missionAge, d.every, d.who, d.say,
    d.time, d.date, d.temp, d.sky, d.left, d.pct, d.round, d.note, d.beat, d.period, d.look || '-', d.title || '', d.artist || '', d.pos ?? 0, d.length ?? 0, +!!d.paused, d.cover ? d.cover.join('') : '-', d.theme || '-', d.air || '', hash(f)].join('\t'));
}
const TITLES = ['X', 'The Rescue', 'Nocturne Op55N1', 'WWWWWWWWWWWWWWWWWWWWWWWW', 'A long mission name that keeps going and going and going and going', 'One Wwwwwwwwwwwwwwwwwww two Mmmmmmmmmmmmmmmmmmmmmm three four'];
for (const s of ['boot', ...C.MOODS]) for (let t = 0; t < 13000; t += 37) add(s, t, t);
for (const s of C.OUTFITS) for (let t = 0; t < 34000; t += 41) add(s, t, t);
for (let seed = 0; seed < 90; seed++) for (const turn of [0, 3]) add('minecraft', 0, turn * 30000 + 6500, { seed: seed * 7919 });
for (const [from, to] of [['calm', 'gta'], ['gta', 'calm'], ['minecraft', 'asleep'], ['love', 'cyberpunk'], ['happy', 'sad']])
  for (let s = 0; s < 400; s += 7) add(to, 5000 + s, s, { from });
for (const s of C.DEATHS) {
  for (let w = 0; w <= C.MAX_STARS[s]; w++) for (const t of [1000, 5000]) add(s, t, t, { data: { wanted: w } });
  for (let a = 0; a < 7000; a += 13) add(s, a, a, { data: { dead: true, deadAge: a, wanted: 3 } });
  for (const mission of TITLES) for (let t = 0; t < 9000; t += 53) {
    add(s, t, t, { data: { mission, wanted: 4 } });
    add(s, t, t, { data: { mission, missionAge: t } });
  }
}
for (const profile of [0, 1, 2, 3, 4]) for (let t = 0; t < 12000; t += 31) {
  add('gta', t, t, { data: { profile, wanted: 6 } });
  add('gta', t, t, { data: { profile, profileAge: t, mission: 'Mission name', wanted: 2 } });
}
for (const say of ['Hi', 'A longer line of my own', 'Wwwwwwwwwwwwwwwwwwwwwwwwwwww', 'one two three four five six seven eight nine ten eleven'])
  for (const s of C.OUTFITS) for (let t = 0; t < 25000; t += 97) add(s, t, t, { data: { say, who: 'Bo', every: 12000, wanted: 1 } });
for (const s of C.OUTFITS) for (let t = 0; t < 40000; t += 397) add(s, t, t, { data: { every: 0 } });
for (const s of C.SCREENS) for (let t = 0; t < 9000; t += 47) add(s, t, t);
for (const sky of C.SKIES) for (const temp of ['-12', '-1', '0', '7', '19', '104', '-104', '']) for (let t = 0; t < 4000; t += 230) {
  if (temp) add('weather', t, t, { data: { sky, temp } });
  add('clock', t, t, { data: { sky, temp } });
}
for (const time of ['01:23', '14:56', ' 7:08', ' 9:49', '20:37']) for (const t of [0, 700]) add('clock', t, t, { data: { time } });
for (let pct = 0; pct <= 100; pct++) add('focus', 0, pct * 60, { data: { pct, left: '05:00' } });
for (const note of ['Hi', 'one two three four five six seven eight nine ten', 'Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwww']) for (let t = 0; t < 4000; t += 60) add('message', t, t, { data: { note } });
for (const s of C.ACTS) for (let t = 0; t < 14000; t += 29) add(s, t, t);
for (const period of [340, 500, 857]) for (let t = 0; t < 6000; t += 23) add('music', t, t, { data: { beat: t + 77, period } });
for (const look in C.ART.LOOK) for (const s of C.SCREENS) for (const sky of s === 'weather' ? C.SKIES : ['snow']) for (let t = 0; t < 4500; t += 61) add(s, t, t, { data: { look, sky } });
// Several at once: everyone in every size of group, and the turns they take.
const names = Object.keys(C.ART.LOOK), groups = [2, 3, 4].flatMap(n => names.map((_, i) => Array.from({ length: n }, (_, j) => names[(i + j * 5) % names.length]).join('+')));
for (const look of groups) for (let t = 0; t < 3500; t += 97) add('music', t, t, { data: { beat: t + 77, period: t < 2500 ? 500 : 0, look } });
for (const n of [2, 5, 6, 7, 9, 12, 14]) for (const s of ['music', 'clock']) for (let t = 0; t < 40000; t += 331) add(s, t, t, { data: { beat: t, period: 600, look: names.slice(-n).join('+') + (n === 5 ? '+nobody' : '') } });
for (const look in C.ART.LOOK) for (let t = 0; t < 7000; t += 23) add('music', t, t, { data: { beat: t + 77, period: t < 5000 ? 500 : 0, look } });
// The song under the head, and the player.
const S = C.SONG, SONGS = [S, { ...S, artist: '' }, { ...S, title: 'A much longer title, with (feat. Someone Else)' }, { ...S, cover: null, length: 0 }, { ...S, paused: true }];
for (const song of SONGS) for (const look of ['', 'kanye', 'donda', 'kanye+jay', 'dropout+cudi+drake', 'cole+kendrick', 'takecare', 'dogs+morale+iceman']) for (let t = 0; t < 16000; t += 83) add('music', t, t, { data: { ...song, look, beat: t, period: 500 } });
for (const song of [{}, ...SONGS]) for (let t = 0; t < 16000; t += 41) add('player', t, t, { data: { ...song, pos: t * 13, beat: t, period: t < 8000 ? 500 : 0 } });
for (const length of [1000, 59999, 600000, 3599000, 3600000, 35999000, 36000000, 359999000]) for (const pos of [0, 0.3, 0.999, 1, 1.2]) add('player', 0, 500, { data: { ...S, length, pos: Math.round(length * pos) } });
for (let t = 0; t < 4000; t += 47) add('focus', t, t, { data: { round: 'Break' } });
for (const [from, to] of [['music', 'player'], ['player', 'clock'], ['calm', 'music'], ['music', 'controller'], ['controller', 'keyboard'], ['keyboard', 'clock']])
  for (let s = 0; s < 400; s += 7) add(to, 5000 + s, s, { from, data: { beat: s, period: 500 } });
// Themes, on everything.
const themes = C.THEMES.map(t => t.name), some = ['', 'kanye', 'donda', 'kanye+jay', 'dropout+cudi+drake', 'kanye+jay+drake+donda'];
themes.forEach((theme, i) => {
  for (const s of ['boot', ...C.MOODS, ...C.OUTFITS, ...C.ACTS, ...C.SCREENS]) for (let t = i * 7; t < 9000; t += 331) add(s, t, t, { data: { theme, period: 500, beat: t } });
  for (let t = 0; t < 30000; t += 173) add('calm', t * 9 + i, t, { data: { theme } });
  for (const look of some) for (const song of [{}, S]) for (let t = i; t < 6000; t += 211) add('music', t, t, { data: { ...song, look, theme, beat: t, period: 500 } });
  for (const s of C.DEATHS) for (let a = 0; a < 6000; a += 271) add(s, a, a, { data: { theme, dead: true, deadAge: a } });
  for (const profile of [null, 0, 4]) for (let t = 0; t < 12000; t += 371) add('gta', t, t, { data: { theme, profile, mission: 'Mission name', wanted: 6 } });
  for (let t = 0; t < 9000; t += 371) add('cyberpunk', t, t, { data: { theme, mission: 'Mission name', wanted: 5 } });
});
// The weather, with and without a theme.
for (const air of ['none', ...Object.keys(C.ART.AIR)]) for (const theme of ['', 'pirate']) {
  for (const s of ['calm', 'asleep', 'clock', 'weather', 'music', 'player', 'gta', 'keyboard']) for (let t = 0; t < 12000; t += 171) add(s, t, t, { data: { theme, air, period: 500, beat: t } });
  for (let t = 0; t < 400000; t += 1777) add('calm', t, t, { data: { theme, air } });
}
for (const look in C.ART.LOOK) for (const s of ['music', 'clock']) for (const theme of ['winter', 'rain', 'easter']) for (let t = 0; t < 1500; t += 143) add(s, t, t, { data: { look, theme, beat: t, period: 500 } });
const run = spawnSync('cargo', ['run', '--release', '--quiet', '--example', 'compare'], { cwd: path.join(__dirname, '../firmware/scene'), input: lines.join('\n') + '\n', encoding: 'utf8' });
process.stdout.write(run.stdout || ''); process.stderr.write(run.stderr || String(run.error || ''));
process.exit(run.status ?? 1);
