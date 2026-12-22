// Design rules, checked on ten seconds of every mood and screen at 25 fps.
const C = require('../design/companion.js');
let bad = 0;
const fail = m => { bad++; console.log('FAIL ' + m); };
const cases = [...C.MOODS, 'clock', 'focus', 'message', 'boot'].map(n => [n, n, {}]);
for (const sky of C.SKIES) for (const temp of ['-20', '-12', '-3', '0', '8', '24', '30'])
  cases.push([`weather ${sky} ${temp}`, 'weather', { data: { sky, temp } }]);
for (const time of ['00:00', '11:11', '23:59', '08:46', '17:27']) cases.push([`clock ${time}`, 'clock', { data: { time } }]);

for (const [label, name, opt] of cases) {
  let clipped = 0, lit = 0, peak = 0, split = 0, frames = 0;
  for (let t = 0; t < 10000; t += 40, frames++) {
    const f = C.render(name, t, opt), n = f.px.reduce((a, b) => a + b, 0);
    clipped += f.clipped; lit += n; peak = Math.max(peak, n);
    // Nothing may cross rows 15/16, where two-tone panels change colour.
    // A sleeping mood's drifting z's leave upwards, so they are clean too.
    for (let x = 0; x < 128; x++) if (f.px[15 * 128 + x] && f.px[16 * 128 + x]) { split++; break; }
  }
  if (clipped && name !== 'asleep') fail(`${label}: ${clipped} pixels drawn off screen`);
  if (split) fail(`${label}: ${split} frames cross the row 15/16 colour split`);
  if (peak > 8192 * 0.25) fail(`${label}: ${(peak / 81.92).toFixed(1)}% of pixels lit`);
  if (!opt.data) console.log(`${label.padEnd(10)} lit avg ${(lit / frames / 81.92).toFixed(1)}%  peak ${(peak / 81.92).toFixed(1)}%`);
}
console.log(bad ? `${bad} problems` : `OK: ${cases.length} cases`);
process.exit(bad ? 1 : 0);
