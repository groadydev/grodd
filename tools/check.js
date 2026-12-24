// Design rules, checked on ten seconds of every mood and screen at 25 fps.
const C = require('../design/companion.js');
let bad = 0;
const fail = m => { bad++; console.log('FAIL ' + m); };
const cases = [...C.MOODS, ...C.OUTFITS, ...C.ACTS, 'clock', 'focus', 'message', 'alone', 'boot'].map(n => [n, n, {}]);
for (const sky of C.SKIES) for (const temp of ['-20', '-12', '-3', '0', '8', '24', '30'])
  cases.push([`weather ${sky} ${temp}`, 'weather', { data: { sky, temp } }]);
for (const time of ['00:00', '11:11', '23:59', '08:46', '17:27']) cases.push([`clock ${time}`, 'clock', { data: { time } }]);

for (const cpu of [0, 50, 100]) cases.push([`pc ${cpu}`, 'pc', { data: { pc: { cpu, cpuTemp: cpu, gpu: cpu, gpuTemp: 100, memory: cpu, fps: cpu * 9 } } }]);
for (const notice of ['Hi', 'Vesktop', 'Bitwarden', 'Microsoft Outlook (new)']) cases.push([`notice ${notice}`, 'notice', { data: { notice } }]);
cases.push(['call muted', 'call', { data: { muted: true } }]);
for (const health of [0, 5, 20]) for (const [night, creeper] of [[0, 0], [1, 0], [0, 1]]) cases.push([`minecraft ${health} ${night} ${creeper}`, 'minecraft', { data: { health, night, creeper, call: 1 } }]);

for (const name in C.MAX_STARS) for (const wanted of [null, 0, 1, C.MAX_STARS[name]]) cases.push([`${name} wanted ${wanted}`, name, { data: { wanted } }]);

C.PROFILES.forEach((who, profile) => {
  cases.push([`gta ${who}`, 'gta', { data: { profile, wanted: 6 } }]);
  cases.push([`gta ${who} on mission`, 'gta', { data: { profile, wanted: 6, mission: 'Mission name' } }]);
  cases.push([`gta ${who} new mission`, 'gta', t => ({ data: { profile, mission: 'Mission name', missionAge: t } })]);
});
for (const song of [{}, C.SONG, { ...C.SONG, title: 'A much longer title, with (feat. Someone Else)', paused: true }]) cases.push([`player ${song.title}`, 'player', t => ({ data: { ...song, pos: t * 20, beat: t, period: 500 } })]);
for (const look of ['', ...Object.keys(C.ART.LOOK)]) cases.push([`music on mission ${look}`, 'music', t => ({ data: { ...C.SONG, beat: t, period: 500, look } })]);
for (const period of [375, 500, 857]) for (const look of ['', ...Object.keys(C.ART.LOOK)]) cases.push([`music ${period} ${look}`, 'music', t => ({ data: { beat: t, period, look } })]);
const names = Object.keys(C.ART.LOOK);
for (const n of [2, 3, 4]) names.forEach((_, i) => { const look = Array.from({ length: n }, (_, j) => names[(i + j * 5) % names.length]).join('+'); cases.push([`music ${look}`, 'music', t => ({ data: { beat: t, period: 500, look } })]); });
// The heaviest ones together.
for (const look of ['wayne+veronica', 'wayne+veronica+eminem', 'hakan+veronica+dropout+michael', 'hakan+veronica+michael+tyler']) cases.push([`music ${look}`, 'music', t => ({ data: { beat: t, period: 500, look } })]);
for (const look in C.ART.LOOK) for (const s of ['clock', 'weather', 'focus', 'message']) cases.push([`${s} ${look}`, s, { data: { look } }]);
// Themes, once with something in the air and once without: only that may cross the split.
C.ART.AIR.none = { kind: 'twinkle', n: 0, art: [] };
for (const { name } of C.THEMES) C.ART.THEMES[name + ' still'] = { ...C.ART.THEMES[name], air: 'none' }, C.ART.HATS[name + ' still'] = C.ART.HATS[name];
for (const theme in C.ART.THEMES) for (const s of ['calm', 'clock', 'minecraft', 'cyberpunk', 'gta', 'batman', 'fortnite', 'keyboard', 'alone', 'music']) cases.push([`${s} ${theme}`, s, t => ({ data: { theme, wanted: 6, mission: 'Mission name', beat: t, period: 500 } })]);
for (const { name: air } of C.WEATHERS) for (const s of ['calm', 'clock', 'gta', 'music', 'weather']) cases.push([`${s} in ${air}`, s, t => ({ data: { air, wanted: 6, beat: t, period: 500 } })]);
const TITLES = ['X', 'The Rescue', 'Playing for Time', 'WWWWWWWWWWWWWWWWWWWWWWWW', 'A long mission name that keeps going and going and going and going'];
for (const name of C.DEATHS) {
  cases.push([`${name} dead`, name, t => ({ data: { dead: true, deadAge: t } })]);
  cases.push([`${name} back from the dead`, name, t => ({ data: { deadAge: t } })]);
  if (C.MAX_STARS[name]) for (const mission of TITLES) {
    cases.push([`${name} new mission ${mission}`, name, t => ({ data: { mission, missionAge: t, wanted: C.MAX_STARS[name] } })]);
    cases.push([`${name} on mission ${mission}`, name, { data: { mission, wanted: C.MAX_STARS[name] } }]);
    const rows = C.missionLines(mission);
    if (rows.length > C.MISSION.rows || rows.some(r => C.textWidth(r) > C.MISSION.width)) fail(`"${mission}" does not fit`);
  }
}

for (const [label, name, opt] of cases) {
  let crowded = 0, clipped = 0, lit = 0, peak = 0, split = 0, frames = 0;
  for (let t = 0; t < 10000; t += 40, frames++) {
    const o = typeof opt === 'function' ? opt(t) : opt, f = C.render(name, t, o), n = f.px.reduce((a, b) => a + b, 0);
    clipped += f.clipped; lit += n; peak = Math.max(peak, n);
    if (label.includes('on mission') && name !== 'music' && f.px.subarray(55 * 128, 56 * 128).some(Boolean)) crowded++;
    // Nothing may cross rows 15/16, where two-tone panels change colour. Portraits may:
    // a dark row through a face looks like a broken display.
    if (o?.data?.air || o?.data?.theme && (name === 'music' || !o.data.theme.endsWith('still'))) continue;
    if (name === 'player') continue;                       // so does a cover
    if (String(o?.data?.look ?? '').split('+').some(l => C.ART.LOOK[l]?.cap)) continue;
    // A sleeping mood's drifting z's leave upwards, so they are clean too.
    for (let x = 0; x < 128; x++) if (f.px[15 * 128 + x] && f.px[16 * 128 + x]) { split++; break; }
  }
  if (crowded) fail(`${label}: ${crowded} frames touch the mission name`);
  if (clipped && !['asleep', 'alone', 'notice'].includes(name)) fail(`${label}: ${clipped} pixels drawn off screen`);
  if (split && name !== 'minecraft' && name !== 'batman') fail(`${label}: ${split} frames cross the row 15/16 colour split`);
  if (peak > 8192 * (label.includes('+') ? 0.52 : 0.3)) fail(`${label}: ${(peak / 81.92).toFixed(1)}% of pixels lit`);
  if (typeof opt !== 'function' && !opt.data) console.log(`${label.padEnd(10)} lit avg ${(lit / frames / 81.92).toFixed(1)}%  peak ${(peak / 81.92).toFixed(1)}%`);
}
// Every line must fit the bubble, and a random list must not repeat early.
for (const [game, { say, random }] of Object.entries(C.LINES)) {
  for (const line of say) {
    const rows = C.wrap(line);
    if (rows.length > 3 || rows.some(r => C.textWidth(r) > C.BUBBLE)) fail(`${game}: "${line}" does not fit`);
  }
  if (random) for (let seed = 0; seed < 500; seed++) {
    const step = 1 + seed % (say.length - 1), used = new Set(say.map((_, i) => (seed + i * step) % say.length));
    if (used.size < say.length) { fail(`${game}: seed ${seed} repeats a line early`); break; }
  }
}
console.log(bad ? `${bad} problems` : `OK: ${cases.length} cases`);
process.exit(bad ? 1 : 0);
