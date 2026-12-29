'use strict';
const C = window.Companion, $ = id => document.getElementById(id);

// ------------------------------------------------------------------- basics
function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'class') el.className = v;
    else if (k in el && k !== 'list') el[k] = v;
    else el.setAttribute(k, v);
  }
  el.append(...children.flat().filter(c => c != null && c !== false));
  return el;
}
const at = (o, path) => path.split('.').reduce((v, k) => v?.[k], o);
async function api(name, body = {}) {
  const r = await fetch('/api/' + name, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  const answer = await r.json().catch(() => ({ error: 'The companion did not answer' }));
  if (!r.ok) throw new Error(answer.error || 'That did not work');
  return answer;
}
const attempt = async (name, body) => { try { return await api(name, body); } catch (e) { toast(e.message === 'Failed to fetch' ? 'The companion is not running' : e.message); return null; } };
let toastTimer;
function toast(text) {
  $('toast').textContent = text; $('toast').classList.add('on');
  clearTimeout(toastTimer); toastTimer = setTimeout(() => $('toast').classList.remove('on'), 3200);
}

// -------------------------------------------------------------- the window
const tell = what => window.ipc.postMessage(what);
document.querySelectorAll('#buttons button').forEach(b => b.addEventListener('click', () => tell(b.dataset.do)));
const EDGE = 5;
const edge = e => sys === 'mac' ? '' : (e.clientY < EDGE ? 'n' : e.clientY >= innerHeight - EDGE ? 's' : '') + (e.clientX < EDGE ? 'w' : e.clientX >= innerWidth - EDGE ? 'e' : '');
addEventListener('mousemove', e => { const d = e.buttons ? '' : edge(e); document.documentElement.style.cursor = d ? d + '-resize' : ''; document.documentElement.classList.toggle('edge', !!d); });
addEventListener('mousedown', e => {
  if (e.button) return;
  const d = edge(e);
  if (d) { e.preventDefault(); e.stopPropagation(); tell(d); } else if (e.target.closest('#bar') && !e.target.closest('button')) tell(e.detail === 2 ? 'maximize' : 'drag');
}, true);
addEventListener('contextmenu', e => { if (!e.target.matches('input')) e.preventDefault(); });
addEventListener('blur', () => document.body.classList.add('idle'));
addEventListener('focus', () => document.body.classList.remove('idle'));

// ---------------------------------------------------------------- settings
let S = null, sys = 'windows', login = false, mods = [], live = null, away = false;
let updates = [];                                          // each control on the page keeps itself current
const fresh = () => $('menu').querySelector('[data-id=general]')?.classList.toggle('fresh', !!live?.update?.new);
const refresh = () => { updates.forEach(u => u()); guide.updates.forEach(u => u()); fresh(); $('cardname').textContent = me(); $('card').setAttribute('aria-label', me()); };
let waiting = null, sendTimer;
const guide = { updates: [], canvas: null, scenes: [], since: 0 };
function merge(into, from) {
  for (const [k, v] of Object.entries(from)) into[k] = v && typeof v === 'object' && !Array.isArray(v) && !v.lat ? merge(into[k] && typeof into[k] === 'object' ? into[k] : {}, v) : v;
  return into;
}
const nest = (path, value) => path.split('.').reduceRight((v, k) => ({ [k]: v }), value);
function set(path, value) {
  merge(S, nest(path, value)); waiting = merge(waiting || {}, nest(path, value));
  theme(); refresh();
  clearTimeout(sendTimer); sendTimer = setTimeout(send, 120);
}
async function send() {
  const patch = waiting; waiting = null;
  const answer = await attempt('settings', patch);
  if (answer && !waiting) take(answer);
}
function take(a) { S = a.settings; sys = document.documentElement.dataset.system = a.system || sys; login = a.login; mods = a.mods; theme(); refresh(); }
const SCHEMES = { cyberpunk: 'nightcity', gta: 'vice', minecraft: 'overworld' };
let themed;
function theme() {
  const t = S.theme, root = document.documentElement, data = root.dataset, game = t.match && live?.playing && !live.pinned && SCHEMES[live.scene];
  const color = game || t.color, key = JSON.stringify([t, color, matchMedia('(prefers-color-scheme: dark)').matches]);
  if (key === themed) return;
  themed = key;
  data.style = t.style; data.mode = t.mode;
  if (color[0] === '#') { delete data.color; root.style.setProperty('--seed', color); } else { data.color = color; root.style.removeProperty('--seed'); }
  if (t.tint) data.tint = ''; else delete data.tint;
}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => S && theme());

// ---------------------------------------------------------------- controls
// Every row can have a second line (sub) and a condition (when).
function row(name, control, { sub, when } = {}) {
  const small = h('span', { class: 'sub' }), el = h('div', { class: 'row' }, h('div', { class: 'name' }, name, small), h('div', { class: 'end' }, control));
  el.dataset.name = name;
  const input = el.querySelector('.end input, .end select, .end button');
  if (input && !input.getAttribute('aria-label')) input.setAttribute('aria-label', name);
  updates.push(() => {
    el.hidden = !!when && !when();
    const text = typeof sub === 'function' ? sub() : sub;
    small.replaceChildren(...[text].flat().filter(Boolean)); small.hidden = !text;
  });
  return el;
}
const group = (title, rows, foot) => {
  const el = h('section', {}, title && h('h2', {}, title), h('div', { class: 'group' }, rows), foot && h('p', { class: 'foot' }, foot));
  updates.push(() => { const all = [...el.querySelectorAll(':scope > .group > .row')]; el.hidden = all.length > 0 && all.every(r => r.hidden); });
  return el;
};
function toggle(name, path, o) {
  const el = h('input', { type: 'checkbox', class: 'switch', role: 'switch', onchange: () => set(path, el.checked) });
  updates.push(() => { el.checked = at(S, path); });
  return row(name, el, o);
}
function menu(options, get, put, label) {
  const el = h('select', { onchange: () => put(options[el.selectedIndex][0]) }, options.map(([, text]) => h('option', {}, text)));
  if (label) el.setAttribute('aria-label', label);
  updates.push(() => {
    const v = get(); let i = options.findIndex(o => o[0] === v);
    if (i < 0) { options.push([v, String(v)]); el.append(h('option', {}, String(v))); i = options.length - 1; }
    el.selectedIndex = i;
  });
  return h('span', { class: 'select' }, el);
}
const popup = (name, path, options, o) => row(name, menu(options.map(x => [...x]), () => at(S, path), v => set(path, v)), o);
function segment(options, get, put, wide) {
  const el = h('div', { class: wide ? 'seg wide' : 'seg', role: 'group' }, options.map(([v, text]) => h('button', { type: 'button', onclick: () => put(v) }, text)));
  updates.push(() => options.forEach(([v], i) => el.children[i].setAttribute('aria-pressed', v === get())));
  return el;
}
const choose = (name, path, options, o) => { const s = segment(options, () => at(S, path), v => set(path, v)); s.setAttribute('aria-label', name); return row(name, s, o); };
function slider(name, path, min, max, show, o) {
  const out = h('output'), el = h('input', { type: 'range', min, max, oninput: () => set(path, +el.value) });
  updates.push(() => { const v = at(S, path); el.value = v; el.style.setProperty('--at', `${(v - min) / (max - min) * 100}%`); out.textContent = show(v); el.setAttribute('aria-valuetext', show(v)); });
  return row(name, [el, out], o);
}
function field(get, put, o = {}) {
  const el = h('input', { type: 'text', class: 'field', autocomplete: 'off', spellcheck: false, ...o, onchange: () => put(el.value), onkeydown: e => { if (e.key === 'Enter') el.blur(); } });
  updates.push(() => { if (document.activeElement !== el) el.value = get(); });
  return el;
}
const time = (name, path, o) => row(name, field(() => at(S, path), v => v && set(path, v), { type: 'time', class: 'field time' }), o);
const button = (text, onclick, kind = '') => h('button', { type: 'button', class: 'btn ' + kind, onclick }, text);
const minutes = (list, zero) => list.map(n => [n, n === 0 ? zero : n < 60 ? `${n} minute${n > 1 ? 's' : ''}` : `${n / 60} hour${n > 60 ? 's' : ''}`.replace('.5', '½').replace('0½', '½')]);
const seconds = list => list.map(n => [n, n < 60 ? `${n} seconds` : n === 60 ? '1 minute' : `${n / 60} minutes`]);

// ---------------------------------------------------------------- the face
const cap = s => s[0].toUpperCase() + s.slice(1);
const NAMES = { minecraft: 'Minecraft', cyberpunk: 'Cyberpunk', gta: 'GTA', batman: 'Batman', fortnite: 'Fortnite', asleep: 'Asleep', boot: 'Wake up', message: 'Note', focus: 'Focus', controller: 'Controller', keyboard: 'Keyboard and mouse', music: 'Nodding to music', pc: 'PC', notice: 'Notification', call: 'In a call', other: 'Other games' };
const label = s => NAMES[s] || cap(s);
const MOODS = [...C.MOODS];
function paint(canvas, frame, { level = 100, off = false, invert = false } = {}) {
  const g = canvas.getContext('2d', { willReadFrequently: true }), s = canvas.width / 128, gap = s >= 4 ? s * 0.12 : 0;
  // Only the pixels that changed, so a still picture costs nothing.
  const lit = canvas.lit ||= new Uint8Array(128 * 64), again = canvas.level !== level;
  canvas.level = level;
  g.globalAlpha = 0.45 + 0.55 * Math.sqrt(level / 100);
  g.fillStyle = '#e8f3ff';
  for (let i = 0; i < lit.length; i++) {
    const on = !off && !!frame.px[i] !== invert ? 1 : 0;
    if (on === lit[i] && !(on && again)) continue;
    lit[i] = on;
    const x = (i & 127) * s, y = (i >> 7) * s;
    g.clearRect(x, y, s, s);
    if (on) g.fillRect(x, y, s - gap, s - gap);
  }
}
// Follows the state like the Pico does, see firmware/scene/src/companion.rs.
const mirror = {
  scene: 'boot', from: null, changed: performance.now(), seed: 0, say: '', deadAt: -1e9, profileAt: -1e9, missionAt: -1e9, craftAt: -1e9, beatAt: 0, now: null,
  hear(s) {
    const t = performance.now(), old = this.now, came = !old || s.scene !== old.scene, when = came ? -1e9 : t;
    if (came || s.mission !== old.mission) this.missionAt = when;
    if (came || s.dead !== old.dead) this.deadAt = when;
    if (came || s.profile !== old.profile) this.profileAt = when;
    if (came || s.night !== old.night || s.creeper !== old.creeper) this.craftAt = when;
    this.songAt = t - (s.song?.pos || 0);
    if (s.music?.period) this.beatAt = t + s.music.next;
    this.now = s;
  },
  frame() {
    const t = performance.now(), s = this.now;
    if (!s) return C.render('boot', t - this.changed, {});
    if (s.scene !== this.scene && t - this.changed >= (this.scene === 'boot' ? 3400 : 400)) {
      this.from = this.scene === 'boot' ? null : this.scene;
      this.scene = s.scene; this.changed = t; this.seed = Math.floor(Math.random() * 1e6);
    }
    const since = t - this.changed, p = s.talk.every ? since % (s.talk.every * 1000) : -1;
    if (!(p >= C.TALK.first && p < C.TALK.first + C.TALK.last) || !this.say) this.say = s.talk.say;
    return C.render(this.scene, t, { from: this.from, since, local: since, seed: this.seed, data: {
      ...s.info, done: s.info.done / 100, note: C.wrap(s.info.note), wanted: s.wanted, mission: s.mission, dead: s.dead, profile: s.profile,
      missionAge: s.announce ? t - this.missionAt : 1e9, deadAge: t - this.deadAt, profileAge: t - this.profileAt,
      period: s.music?.period || 0, beat: s.music?.period ? ((t - this.beatAt) % s.music.period + s.music.period) % s.music.period : 0,
      look: s.dress, theme: s.theme, air: s.air, ...s.song, pos: s.song?.paused ? s.song.pos : t - this.songAt, every: s.talk.every * 1000, who: s.talk.who, say: this.say,
      pc: s.pc || undefined, notice: s.notice, call: s.call > 0, muted: s.call === 2, health: s.health, night: s.night, creeper: s.creeper, craftAge: t - this.craftAt } });
  }
};
const hovered = { canvas: null, scene: null, since: 0, theme: '', air: '' };
const still = matchMedia('(prefers-reduced-motion: reduce)');
let nextFrame;
// Its own clock: following the monitor would wake it 144 times a second on some.
function loop() {
  clearTimeout(nextFrame);
  if (document.hidden || live?.covered) return; // goes on when the window is back
  const t = performance.now();
  nextFrame = setTimeout(loop, still.matches ? 500 : document.hasFocus() ? 30 : 60); // Windows counts in steps of 16
  const f = mirror.frame(), look = live?.look;
  for (const c of document.querySelectorAll('canvas.live, #card canvas')) if (c.offsetParent) paint(c, f, look);
  if (guide.canvas?.isConnected) paint(guide.canvas, guideFrame(t));
  if (hovered.canvas?.isConnected) paint(hovered.canvas, C.render(hovered.scene, t - hovered.since + 1500, { data: { ...EXAMPLE_FOR(hovered.scene), theme: hovered.theme, air: hovered.air, pos: C.SONG.pos + t - hovered.since, beat: t - hovered.since, period: 560 } }));
}
const EXAMPLE_FOR = s => s === 'player' ? C.SONG : s === 'pc' ? { pc: { cpu: 23, cpuTemp: 54, gpu: 64, gpuTemp: 61, memory: 48, fps: 144 } } : s === 'notice' ? { notice: 'Discord' } : {};
const EXAMPLE = { sky: 'sun', temp: '21', done: 0.4, get note() { return [`Hi, I'm ${me()}!`]; }, date: 'Tue 22 Dec' };
function tiles(scenes) {
  return h('div', { class: 'tiles' }, scenes.map(s => {
    const c = h('canvas', { width: 256, height: 128 }), rest = () => paint(c, C.render(s, s === 'sad' ? 1000 : 2300, { data: { ...EXAMPLE, ...EXAMPLE_FOR(s) } }));
    rest();
    const el = h('button', { type: 'button', class: 'tile', onclick: () => hold(live?.pinned === s ? null : s),
      onmouseenter: () => Object.assign(hovered, { canvas: c, scene: s, theme: '', air: '', since: performance.now() }), onmouseleave: () => { hovered.canvas = null; rest(); } },
      h('span', {}, c), h('em', {}, label(s)));
    updates.push(() => el.setAttribute('aria-pressed', live?.pinned === s));
    return el;
  }));
}
// What everyone wears. Pointing at one brings it to life.
const costumes = () => gallery('wear.theme', [{ name: 'none', label: 'Just ' + me() }, ...C.THEMES], theme => ({ theme, air: '' }));
// The weather, on whatever it wears now.
const airs = () => gallery('wear.air', [{ name: 'theme', label: 'From the theme' }, { name: 'none', label: 'None' }, ...C.WEATHERS], air => ({ theme: S.wear.theme, air: air === 'theme' ? '' : air }));
function gallery(path, all, data) {
  return h('div', { class: 'tiles' }, all.map(({ name, label }) => {
    const c = h('canvas', { width: 256, height: 128 }), rest = () => paint(c, C.render('calm', name === 'storm' ? 7410 : 3400, { data: data(name) }));
    let drawn;
    const el = h('button', { type: 'button', class: 'tile', onclick: () => set(path, name),
      onmouseenter: () => Object.assign(hovered, { canvas: c, scene: 'calm', ...data(name), since: performance.now() - 1900 }), onmouseleave: () => { hovered.canvas = null; rest(); } },
      h('span', {}, c), h('em', {}, label));
    updates.push(() => { el.setAttribute('aria-pressed', at(S, path) === name); const now = JSON.stringify(data(name)); if (now !== drawn) { drawn = now; rest(); } });
    return el;
  }));
}
const demo = { wanted: 3, profile: 0, mission: false, dead: false, health: 13, night: false, creeper: false };
// The same as the button on the desk, only straight to the one you want.
const VIEWS = [['character', () => me()], ['player', () => 'Player'], ['clock', () => 'Clock'], ['weather', () => 'Weather'], ['pc', () => 'PC'], ['focus', () => 'Focus'], ['walk', () => 'Walk']];
async function view(v) { if (live?.pinned) await hold(null); set('view', v); setTimeout(poll, 250); }
const press = async button => { await attempt('press', { button }); setTimeout(poll, button ? 600 : 0); };
// Previous, pause and next, while there is a song.
function player() {
  const icon = (what, name, d) => { const b = h('button', { type: 'button', title: name, 'aria-label': name, onclick: () => press(what) }); b.innerHTML = `<svg viewBox="0 0 16 16"><path d="${d}"/></svg>`; return b; };
  const pause = 'M5 3h2.200v10H5zM8.800 3H11v10H8.800z', play = 'M5 3v10l8-5z', middle = icon('pause', 'Pause', pause);
  const el = h('div', { class: 'player', role: 'group', 'aria-label': 'Music' }, icon('previous', 'Previous song', 'M3 3.500h1.800v9H3zM13 3.500v9L5.500 8z'), middle, icon('next', 'Next song', 'M11.200 3.500H13v9h-1.800zM3 3.500v9L10.500 8z'));
  updates.push(() => {
    const still = !!live?.song?.paused, name = still ? 'Play' : 'Pause';
    el.hidden = !live?.song;
    if (middle.title === name) return;
    middle.title = name; middle.setAttribute('aria-label', name); middle.querySelector('path').setAttribute('d', still ? play : pause);
  });
  return el;
}
function views() {
  const el = segment(VIEWS.filter(([v]) => v !== 'walk' || there('roam')).map(([v, name]) => [v, name()]), () => live?.pinned ? '' : S.view, view, true);
  el.setAttribute('aria-label', 'What it shows');
  updates.push(() => { const w = el.children[3]; w.disabled = !live?.weather.ready; w.title = w.disabled ? 'Pick a town under Clock & Weather first' : ''; });
  return el;
}
async function hold(scene) {
  if (scene === null || scene !== live?.pinned) demo.dead = false;
  await attempt('hold', { scene, wanted: demo.wanted, profile: demo.profile, dead: demo.dead, mission: demo.mission ? 'Example job' : null, health: demo.dead ? 0 : demo.health, night: demo.night, creeper: demo.creeper });
  setTimeout(poll, 60);
}

// ------------------------------------------------------------------- pages
let tab = 'moods', gameTab = 'cyberpunk';
const redraw = () => show(current, true);
const OUTFITS = ['cyberpunk', 'gta', 'minecraft', 'batman', 'fortnite'], PLAYS = ['controller', 'keyboard'];
// Release notes, as plain elements. If they have a section about what is new, only that.
function notes(text) {
  const parts = text.replace(/\r/g, '').split(/^(?=## )/m), fresh = parts.filter(p => /^## New\b/i.test(p));
  const plain = s => s.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\*\*|`/g, '');
  return (fresh.length ? fresh : parts).join('\n').split('\n').map(l => l.trim()).filter(Boolean).map(l =>
    /^#+ /.test(l) ? h('b', {}, plain(l.replace(/^#+ (New: *)?/i, '')).replace(/^./, c => c.toUpperCase())) : /^[-*] /.test(l) ? h('li', {}, plain(l.slice(2))) : h('p', {}, plain(l)));
}
const me = () => S?.name.trim() || 'Grodd';
/** The words for the system it runs on. */
const by = o => o[sys] ?? o.else, OS = () => by({ windows: 'Windows', mac: 'macOS', linux: 'Linux' });
const TRAY = () => by({ windows: 'You find the app next to the clock on the taskbar', mac: 'You find the app in the menu bar', linux: 'You find the app next to the clock. If your desktop has no place for it there, open Grodd again' });
/** Only Windows has names that end in .exe. */
const bare = exe => exe.replace(/\.exe$/i, ''), typed = v => sys !== 'windows' || /[.*]/.test(v) ? v : v + '.exe', LIKE = () => by({ windows: 'Or type a file name, like app.exe', mac: 'Or type its name in Finder', linux: 'Or type the name of its command' });
const PRESSING = 'For push buttons. If one has four legs, use two that are diagonal to each other. Pause also plays again. In most music apps, Previous song first goes back to the start of the song, and to the one before if you press again.';
// What goes where, and how far an installation is. Also used by the guide.
const WIRES = {
  pico: [['GND', 'GND, pin 38'], ['VCC', '3V3 OUT, pin 36'], ['SCL', 'GP5, pin 7'], ['SDA', 'GP4, pin 6']],
  arduino: [['GND', 'GND'], ['VCC', '5V'], ['SCL', 'A5'], ['SDA', 'A4']]
};
const wire = (a, b) => h('div', { class: 'row' }, h('div', { class: 'name' }, a), h('span', { class: 'sub' }, b));
const PROGRESS = {
  pico: d => d.wiping ? '' : { waiting: 'Waiting for the Pico. Hold BOOTSEL while you plug it in.', copying: 'Copying. Leave it plugged in.', done: 'Installed. It is waking up.' }[d.installing] || d.installing,
  arduino: d => { const i = d.wiping ? '' : d.installing; return !i ? '' : i === 'waiting' ? 'Getting ready' : i.startsWith('copying') ? `Copying, ${i.slice(8)}%. Leave it plugged in.` : i === 'done' ? d.connected ? '' : 'Installed. It is waking up.' : i; }
};
const isBusy = d => /^(goodbye|waiting|copying)/.test(d.installing || '');
// The ports there are. The one that was picked stays, also when it is unplugged.
function ports() {
  const d = () => live?.arduino || { ports: [] }, port = () => S.arduino.port, pick = h('select', { 'aria-label': 'Port', onchange: () => set('arduino.port', pick.value) });
  let shown = null;
  updates.push(() => {
    const list = [['', d().ports.length ? 'Choose' : 'None found'], ...d().ports.map(p => [p.port, `${p.port} (${p.name})`])];
    if (port() && !d().ports.some(p => p.port === port())) list.push([port(), `${port()} (unplugged)`]);
    if (shown !== JSON.stringify(list)) { shown = JSON.stringify(list); pick.replaceChildren(...list.map(([v, text]) => h('option', { value: v }, text))); }
    pick.value = port(); pick.disabled = isBusy(d());
  });
  return pick;
}
const PAGES = {
  companion: { get name() { return me(); }, page: () => {
    const title = h('b'), back = h('button', { type: 'button', class: 'link', onclick: () => hold(null) }, 'Stop showing this'), why = h('small');
    updates.push(() => {
      title.textContent = away ? 'Something went wrong' : live ? live.reason : 'Starting';
      why.textContent = away ? 'Quit Grodd and start it again' : live?.look.off ? 'The screen is off right now' : live?.device.connected ? 'Live on your Pico' : live?.arduino?.connected ? 'Live on your Arduino' : 'Preview. No Pico or Arduino connected yet';
      back.hidden = !live?.pinned || away; why.hidden = !back.hidden;
    });
    const set_ = { moods: MOODS, games: [...OUTFITS, ...PLAYS], screens: ['clock', 'weather', 'pc', 'focus', 'message', 'notice', 'call', 'music', 'player', 'boot'] };
    const pick = k => v => { demo[k] = v; hold(live.pinned); };
    const flip = (name, key) => h('label', {}, name, h('input', { type: 'checkbox', class: 'switch', checked: demo[key], onchange: e => pick(key)(e.target.checked) }));
    const tries = h('div', { class: 'try' },
      h('label', {}, 'Stars', menu([0, 1, 2, 3, 4, 5, 6].map(n => [n, String(n)]), () => demo.wanted, pick('wanted'))),
      h('label', { id: 'tryprofile' }, 'Profile', menu(C.PROFILES.map((n, i) => [i, n]), () => demo.profile, pick('profile'))),
      flip('Job name', 'mission'),
      h('label', {}, 'Health', menu([20, 13, 6, 3].map(n => [n, `${n / 2} hearts`]), () => demo.health, pick('health'))), flip('Night', 'night'), flip('Creeper', 'creeper'),
      button('Die', () => { demo.dead = !demo.dead; hold(live.pinned); }));
    updates.push(() => { const p = live?.pinned; tries.hidden = !OUTFITS.includes(p) || p === 'batman' || p === 'fortnite'; [...tries.children].forEach((x, i) => { x.hidden = i === 6 ? false : i > 2 ? p !== 'minecraft' : p === 'minecraft' || i === 1 && p !== 'gta'; }); tries.lastChild.textContent = demo.dead ? 'Come back' : 'Die'; });
    const say = h('input', { type: 'text', class: 'field wide', maxLength: 48, placeholder: 'Write a note for the screen', 'aria-label': 'Note' });
    return [
      h('div', { class: 'hero' }, h('button', { type: 'button', class: 'device', title: 'Next screen', 'aria-label': 'Next screen', onclick: () => press() }, h('span', { class: 'glass' }, h('canvas', { class: 'live', width: 768, height: 384 }))),
        h('div', { class: 'now' }, title, back, why), player()),
      h('section', {}, h('div', { class: 'group' }, h('div', { class: 'bar', style: 'padding-bottom:10px' }, views())),
        h('p', { class: 'foot' }, 'It stays on the one you pick. Clicking the picture, or pressing the button on the Pico or Arduino, goes to the next one. While there is music, one press swaps the character and the player, and pressing again quickly goes on to the clock. The weather joins in once you pick a town.')),
      h('section', {}, h('h2', {}, 'Try one out'), h('div', { class: 'group' },
        h('div', { class: 'bar' }, segment([['moods', 'Moods'], ['games', 'Games'], ['screens', 'Screens and music']], () => tab, v => { tab = v; redraw(); })), tiles(set_[tab]), tries),
        h('p', { class: 'foot' }, 'Click one to keep it on the screen, and again to let go.')),
      group(null, [h('form', { class: 'row', onsubmit: e => { e.preventDefault(); if (say.value.trim()) { attempt('say', { text: say.value }); say.value = ''; setTimeout(poll, 60); } } }, say, h('button', { class: 'btn main' }, 'Send'))]),
      group('Behaviour', [
        row('Name', field(() => S.name, async v => { await set('name', v.trim() || 'Grodd'); redraw(); attempt('say', { text: `Hi, I'm ${me()}!` }); setTimeout(poll, 60); }, { maxLength: 16 }), { sub: 'It says hello with its new name' }),
        toggle('Follow what I do', 'follow', { sub: 'React to games, music, programs and breaks' }),
        popup('When nothing is open', 'mood', [['mix', 'A mix of moods'], ...MOODS.map(m => [m, label(m)])]),
        popup('Fall asleep after', 'sleep_minutes', minutes([1, 2, 5, 10, 15, 30, 60, 0], 'Never'), { sub: 'Without keyboard or mouse, outside games', when: () => S.follow })])];
  } },
  games: { name: 'Games', color: '#ff375f', icon: '<path d="M5.5 5h5a3.5 3.5 0 0 1 3.4 4.3l-.5 2.2c-.4 1.6-2 1.7-2.8.6L9.5 11h-3l-1.1 1.1c-.8 1.1-2.4 1-2.8-.6l-.5-2.2A3.5 3.5 0 0 1 5.5 5zM5.7 7v2M4.7 8h2M10.6 8h.1"/>', page: () => {
    const g = gameTab, p = 'games.' + g, on = () => at(S, p).on, mod = { cyberpunk: 'Cyberpunk 2077', gta: 'GTA 6', minecraft: 'Minecraft' }[g];
    const tabs = h('div', { class: 'bar', style: 'padding:0 0 16px' }, segment([...OUTFITS, 'other'].map(o => [o, NAMES[o]]), () => gameTab, v => { gameTab = v; redraw(); }));
    if (g === 'other') return [tabs,
      group(null, [toggle('Play along in other games', p + '.on', { sub: 'With a controller, or a keyboard and mouse, whichever you use' })], 'For every game without an outfit of its own. ' + by({ windows: 'Games from Steam, Epic and other shops are found by themselves, and so are those Windows knows.', mac: 'Games from Steam are found by themselves.', linux: 'Games from Steam and Heroic are found by themselves.' })),
      h('section', {}, h('div', { class: 'group' }, tiles(PLAYS))),
      group(null, [row('Is a game missing?', button('Open Programs', () => open('programs')), { sub: 'Add it there and choose Other game. Choose a mood instead for a program that is no game' })])];
    const rows = [toggle('Dress up while I play', p + '.on')];
    if (g === 'minecraft') rows.push(toggle('Hearts', p + '.hearts', { sub: 'How much health you have left', when: on }), toggle('React to danger', p + '.react', { sub: 'A torch at night, and a fright when a creeper hisses next to you', when: on }), toggle('Die when I die', p + '.death', { when: on }));
    else if (mod) {
      rows.push(toggle('Wanted stars', p + '.stars', { when: on }));
      if (g === 'gta') rows.push(toggle('Criminal Profile', p + '.profile', { sub: 'Calmer as a Professional, wilder at every step down', when: on }));
      rows.push(toggle('Job name', p + '.mission', { when: on }), toggle('Announce new jobs', p + '.announce', { when: () => on() && at(S, p).mission }), toggle('Die when I die', p + '.death', { when: on }));
    }
    const out = [tabs, group(null, rows, g === 'batman' ? 'For any game with Batman in its name: the Arkham games, Telltale\'s, the LEGO ones and those that are still to come.' : undefined)];
    if (mod) {
      const act = h('span', { class: 'end' }), m = () => mods.find(x => x.name === mod) || {};
      const craft = g === 'minecraft', job = () => live?.jobs?.[mod] || {}, spots = () => m().places || [], left = () => spots().filter(x => !x.installed);
      const change = on_ => async () => {
        const get = on_ && !m().ready, go = async () => { const a = await attempt('mod', { name: mod, on: on_ }); setTimeout(poll, 60); if (a) { take(a); if (!get) toast(on_ ? 'Installed. It works from the next time you start the game.' : 'Removed'); } };
        if (!get) return go();
        ask(`Install ${m().needs} too?`, craft ? 'Minecraft cannot load mods by itself. Fabric does that, and most mods are made for it. This adds a Fabric version to the Minecraft Launcher, next to the ones you have. Pick it there to play with the mod.'
          : `The mod needs ${m().needs}, which is not there yet. This downloads the newest version from its makers on GitHub (${m().from.slice(19)}), checks it and adds it to the game's folder. Files that are there already stay as they are.${g === 'gta' ? ' Close the game first. Without its cheat menu.' : ''}`, 'Install both', go);
      };
      let shown;
      updates.push(() => {
        const s = JSON.stringify([m(), job().step]); if (s === shown) return; shown = s;
        act.replaceChildren(...!m().installed ? [button('Install', change(true), 'main')] : [m().current ? '' : button(left().length ? 'Install in the rest' : 'Update', change(true), 'main'), !m().ready ? button('Repair', change(true), 'main') : '', button('Remove', change(false))]);
        act.querySelectorAll('button').forEach(b => { b.disabled = !!job().step || b.classList.contains('main') && (!m().found || m().blocked); });
      });
      const lacks = () => m().blocked ? `Another version of ${m().needs}, or another mod loader, is in the way` : '';
      const said = () => ({ fetching: `Getting ${m().needs}`, installing: `Installing ${m().needs}` })[job().step] || job().error || (!m().found ? { gta: 'VODKA was not found, so there is no game to install it in', minecraft: 'No Minecraft was found', cyberpunk: 'The game was not found in Steam' }[g]
        : lacks() || (m().installed && !m().ready ? `${m().needs} is gone, so the mod does not work` : !m().installed ? m().ready ? 'Not installed' : `Not installed. ${m().needs} comes along` : left().length ? `Installed in ${spots().length - left().length} of ${spots().length}` : !m().current ? 'A newer version is ready' : craft && live?.crafting ? 'Installed, and playing along right now' : 'Installed'));
      const where = h('div'); let drew;
      if (craft) updates.push(() => { const k = JSON.stringify(spots()); if (k === drew) return; drew = k; where.replaceChildren(...spots().map(x => h('div', { class: 'row' }, h('div', { class: 'name' }, x.name, h('span', { class: 'sub' }, x.launcher)), h('span', { class: 'sub' }, x.installed ? 'Installed' : 'Not installed')))); });
      out.push(group('Game mod', [row(mod, act, { sub: said }), craft && where, craft && row('Another launcher', button('Show the file', () => attempt('mod_file')), { sub: 'Put this file in the mods folder of any Minecraft that is not listed' })].filter(Boolean),
        craft ? 'Hearts, night, creepers and deaths come from a small mod. The same file works with Fabric, Quilt, Forge and NeoForge, in Minecraft for Java. It only reads your game, and tells only this PC. Friends and servers do not need it.'
          : `Stars, jobs${g === 'gta' ? ', profile' : ''} and deaths come from a small mod. It only reads your game.`));
    }
    const fits = s => { const l = C.wrap(s); return l.length <= 3 && l.every(x => C.textWidth(x) <= C.BUBBLE); };
    const talks = () => on() && at(S, p).speak, lines = () => at(S, p).lines, list = h('div', { class: 'group' });
    let drawn;
    const save = l => { drawn = null; set(p + '.lines', l); };
    updates.push(() => {
      const key = JSON.stringify(lines()); if (key === drawn || list.contains(document.activeElement) && drawn) return; drawn = key;
      list.replaceChildren(...lines().map((text, i) => {
        const note = h('small', { class: 'bad' }, 'Too long for the bubble'), check = v => { note.hidden = fits(v); };
        const el = h('input', { type: 'text', class: 'field wide', value: text, maxLength: 48, spellcheck: false, 'aria-label': `Line ${i + 1}`, oninput: () => check(el.value),
          onkeydown: e => { if (e.key === 'Enter') el.blur(); }, onblur: () => { if (el.value !== lines()[i]) save(lines().map((x, j) => j === i ? el.value : x).filter(x => x.trim())); } });
        check(text);
        return h('div', { class: 'row' }, el, note, h('button', { type: 'button', class: 'x', 'aria-label': 'Remove line', onclick: () => save(lines().filter((_, j) => j !== i)) }, '×'));
      }), (() => {
        const el = h('input', { type: 'text', class: 'field wide', placeholder: 'Add a line', maxLength: 48, spellcheck: false, 'aria-label': 'New line' });
        return h('form', { class: 'row', onsubmit: e => {
          e.preventDefault(); if (!el.value.trim()) return;
          if (!fits(el.value)) return toast('That is too long for the bubble');
          el.blur(); save([...lines(), el.value]); refresh(); list.querySelector('form input').focus();
        } }, el, h('button', { class: 'btn' }, 'Add'));
      })());
    });
    const said = h('section', {}, h('h2', {}, 'Lines'), list, h('p', { class: 'foot' }, 'One is picked at random each time. Up to three short rows fit in the bubble.'));
    updates.push(() => { said.hidden = !talks(); });
    const room = g === 'minecraft' ? 70 : g === 'gta' ? 28 : mod ? 36 : 70;
    out.push(group('Talking', [toggle('Say something now and then', p + '.speak', { when: on }),
      row('Name', field(() => at(S, p).who, v => C.textWidth(v.trim()) <= room ? set(p + '.who', v) : (toast('That name is too wide for the screen'), refresh()), { maxLength: 16 }), { when: talks }),
      popup('How often', 'talk_seconds', seconds([10, 15, 20, 30, 45, 60, 120, 300, 600]), { sub: 'The same for every game', when: talks })]), said);
    return out;
  } },
  programs: { name: 'Programs', color: '#5e5ce6', icon: '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 6h12M4 4.5h.1M6 4.5h.1"/>', page: () => {
    const scenes = [...MOODS.map(m => [m, label(m)]), ...OUTFITS.map(o => [o, NAMES[o] + ' outfit']), ['game', 'Other game']], list = h('div', { class: 'group' });
    let drawn;
    updates.push(() => {
      const key = JSON.stringify(S.programs.map(p => p.exe)); if (key === drawn) return; drawn = key;
      const change = (i, v) => { set('programs', v ? S.programs.map((p, j) => j === i ? { ...p, ...v } : p) : S.programs.filter((_, j) => j !== i)); };
      list.replaceChildren(...S.programs.map((p, i) => {
        const pick = h('select', { 'aria-label': `Mood for ${p.name}`, onchange: () => change(i, { scene: scenes[pick.selectedIndex][0] }) }, scenes.map(([, t]) => h('option', {}, t)));
        pick.selectedIndex = scenes.findIndex(s => s[0] === p.scene);
        return h('div', { class: 'row' }, h('div', { class: 'name' }, p.name, h('span', { class: 'sub' }, p.exe)), h('span', { class: 'select' }, pick), h('button', { type: 'button', class: 'x', 'aria-label': `Remove ${p.name}`, onclick: () => change(i, null) }, '×'));
      }), h('div', { class: 'row' }, h('div', { class: 'name' }, S.programs.length ? '' : 'No programs yet'), button('Add a program', addProgram)));
    });
    return [h('section', {}, list, h('p', { class: 'foot' }, `${me()} takes on this mood while the program is in front. An outfit stays on as long as the program is open.`))];
  } },
  pc: { name: 'PC Health', color: '#32ade6', icon: '<rect x="4" y="4" width="8" height="8" rx="1.500"/><path d="M6.500 4V2M9.500 4V2M6.500 14v-2M9.500 14v-2M4 6.500H2M4 9.500H2M14 6.500h-2M14 9.500h-2"/>', page: () => {
    const v = () => live?.vitals || {}, percent = n => n == null ? 'Unknown' : n + '%', warm = n => n == null ? '' : `, ${n}°C`;
    const part = (name, get, sub) => { const bar = h('i'), out = h('output'); updates.push(() => { const n = get(); bar.style.width = (n || 0) + '%'; out.textContent = live?.vitals ? percent(n) : ''; }); const r = row(name, [h('span', { class: 'load' }, bar), out], { sub }); return r; };
    return [
      group(null, [row('On the screen', button('Show it', () => view('pc')), { sub: () => S.view === 'pc' ? 'It is there now' : `${me()} shows the numbers, and sweats along when your PC works hard` })]),
      group('Right now', [part('Processor', () => v().cpu, () => v().cpuTemp == null ? sys === 'windows' ? 'Temperature unknown, see below' : 'Temperature unknown' : `${v().cpuTemp}°C`), part('Graphics card', () => v().gpu, () => v().gpuTemp == null ? 'Temperature unknown' : `${v().gpuTemp}°C`), part('Memory', () => v().memory)]),
      group('Frames per second', [row('In games', button('Allow', () => ask('Let Grodd count frames?', 'Windows only lets some accounts do that. This adds yours to the group Performance Log Users. An administrator has to agree, and it works once you have signed out of Windows and in again.', 'Allow', async () => { if (await attempt('count_frames')) toast('Allowed. Sign out of Windows and in again.'); })), { when: () => !!live?.barred, sub: () => 'Windows does not let this account count frames' }),
        row('In games', h('output'), { when: () => !live?.barred, sub: () => v().fps != null ? `${v().fps} right now` : sys === 'windows' ? 'Shows while a game is open' : 'Shows while you play Minecraft' })],
        by({ windows: 'Windows itself counts the pictures a game makes, so nothing is added to the game. Minecraft tells it through its own mod.', else: `Only in Minecraft, with the mod from its page. ${OS()} does not tell it about other games.` })),
      sys === 'windows' && group('Processor temperature', [row('Libre Hardware Monitor', button('Get it', () => window.open('https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases/latest')), { sub: () => v().cpuTemp == null ? 'Not found' : 'Found' })],
        'Windows does not tell how warm the processor is. This free program can. Start it, turn on Remote Web Server under Options, and leave it running.')].filter(Boolean);
  } },
  notices: { name: 'Notifications & Discord', color: '#ff3b30', icon: '<path d="M8 2.200a4 4 0 0 0-4 4c0 3.300-1.300 4.300-1.300 4.300h10.600S12 9.500 12 6.200a4 4 0 0 0-4-4zM6.700 12.700a1.400 1.400 0 0 0 2.600 0"/>', page: () => {
    const on = () => S.notices.on, list = h('div', { class: 'group' }); let drawn;
    updates.push(() => {
      const key = JSON.stringify(S.notices.hidden); if (key === drawn) return; drawn = key;
      const el = h('input', { type: 'text', class: 'field wide', placeholder: 'Name of an app, like Outlook', maxLength: 24, spellcheck: false, 'aria-label': 'App to leave out' });
      list.replaceChildren(...S.notices.hidden.map((n, i) => h('div', { class: 'row' }, h('div', { class: 'name' }, n), h('button', { type: 'button', class: 'x', 'aria-label': `Remove ${n}`, onclick: () => set('notices.hidden', S.notices.hidden.filter((_, j) => j !== i)) }, '×'))),
        h('form', { class: 'row', onsubmit: e => { e.preventDefault(); const v = el.value.trim(); if (v && !S.notices.hidden.some(n => n.toLowerCase() === v.toLowerCase())) set('notices.hidden', [...S.notices.hidden, v]); el.value = ''; } }, el, h('button', { class: 'btn' }, 'Add')));
    });
    const quiet = h('section', {}, h('h2', {}, 'Leave out'), list, h('p', { class: 'foot' }, 'Write the name the way it is on the sign.'));
    updates.push(() => { quiet.hidden = !on(); });
    const signs = sys === 'mac' ? [] : [group('Notifications', [toggle('Hold up a sign', 'notices.on', { sub: () => live?.trouble && on() ? by({ windows: 'Windows does not let Grodd see them', else: 'Your desktop does not let Grodd see them' }) : 'With the name of the app, never what it says' }),
        row('Permission', button('Open Settings', () => attempt('notice_settings')), { when: () => sys === 'windows' && on() && !!live?.trouble, sub: 'Turn on notification access there, also for desktop apps' }),
        popup('For', 'notices.seconds', seconds([3, 5, 8, 12, 20, 30]), { when: on }), toggle('Also during games', 'notices.in_games', { when: on }), toggle('Also while I focus', 'notices.in_focus', { sub: 'While the focus timer runs', when: on }),
        row('Try it', button('Show', () => hold(live?.pinned === 'notice' ? null : 'notice')), { when: on, sub: 'Press again to let go' })], 'Press the button on the board to put a sign away.'), quiet];
    return [...signs,
      group('Discord', [toggle('Headset during calls', 'discord.on', { sub: () => !S.discord.on ? '' : live?.calling === 2 ? 'In a call now, muted' : live?.calling ? 'In a call now' : 'Not in a call' })],
        'Works with Discord, Vesktop and others like it. Grodd sees that they have the microphone open, and never listens. A small headset shows during games. ' + by({ windows: 'The microphone is crossed out when it is muted in Windows, on the headset itself, or by another program. The mute button in Discord is not shown, because Discord does not tell.', linux: 'The microphone is crossed out when it is muted in the sound settings. The mute button in Discord is not shown, because Discord does not tell.', mac: 'Whether you are muted is not shown, because macOS and Discord do not tell. macOS also lets no app see the notifications of others, so those are not here.' }))];
  } },
  music: { name: 'Music', color: '#fc3c44', icon: '<path d="M6 11.500V3.500l7-1.300v8M6 5.800l7-1.300"/><circle cx="4.300" cy="11.700" r="1.700"/><circle cx="11.300" cy="10.300" r="1.700"/>', page: () => {
    const speed = async faster => { await attempt('speed', { faster }); setTimeout(poll, 150); };
    const on = () => S.music.on && S.follow, m = () => live?.music, list = h('div', { class: 'group' });
    let drawn;
    updates.push(() => {
      const key = JSON.stringify(S.music.apps); if (key === drawn) return; drawn = key;
      list.replaceChildren(...S.music.apps.map((a, i) => h('div', { class: 'row' }, h('div', { class: 'name' }, a.name, h('span', { class: 'sub' }, a.exe)),
        h('button', { type: 'button', class: 'x', 'aria-label': `Remove ${a.name}`, onclick: () => set('music.apps', S.music.apps.filter((_, j) => j !== i)) }, '×'))),
        h('div', { class: 'row' }, h('div', { class: 'name' }, S.music.apps.length ? '' : 'None added'), button('Add a music app', addMusic)));
    });
    const mine = h('section', {}, h('h2', {}, 'Your music apps'), list, h('p', { class: 'foot' }, by({ windows: 'Spotify, Apple Music, iTunes, TIDAL, Deezer, YouTube Music, Amazon Music, Qobuz, foobar2000, MusicBee, AIMP, Winamp, Plexamp, Cider and Sonora already work.', mac: 'Spotify, Apple Music, TIDAL, Deezer, Plexamp and Cider already work. Only Spotify and Apple Music tell which song it is.', linux: 'Spotify, Rhythmbox, Strawberry, Elisa, Amberol, Lollypop, Plexamp and Cider already work.' }) + ' If you add a browser here, it nods to every sound the browser makes, not only to songs.'));
    updates.push(() => { mine.hidden = !on(); });
    return [
      group(null, [toggle('Nod along to music', 'music.on', { sub: () => S.follow ? 'Games and notes go first' : `Turn on Follow what I do on the ${me()} page first` }),
        toggle('Songs in a browser', 'music.browser', { when: () => on() && sys !== 'mac', sub: 'YouTube, YouTube Music, Spotify and more. Other videos are left alone' }),
        row('On the screen', segment([['character', 'Nodding'], ['player', 'Player']], () => S.view, view), { when: on, sub: () => S.view === 'player' ? 'The player, with the cover and how far the song is' : S.view === 'character' ? 'Nodding to the beat' : `The ${S.view === 'focus' ? 'focus timer' : S.view}` }),
        row('Playing now', h('span', { class: 'sub' }), { when: on, sub: () => live?.playing && !m() ? 'Not listening during games' : !m() ? 'Nothing yet' : [m().title || live.song?.title ? (m().title || live.song.title) + ', ' : '', m().name] }),
        row('Nodding', [['Half speed', false], ['Double speed', true]].map(([t, f]) => Object.assign(button(t, () => speed(f)), { ariaLabel: t })), { when: () => on() && m() && !live.playing,
          sub: () => m()?.period ? `${Math.round(60000 / m().period)} times a minute${m().heard ? '' : ', from memory'}` : 'Listening for the beat. This takes at least 10 seconds in a new song' })],
        'To find the beat, it listens to the sound your music app or browser makes, only while music plays. ' + by({ windows: 'On Windows 10 it has to listen to everything your speakers play. ', mac: 'macOS asks for your permission the first time, and again after an update. You can change it in System Settings, under Privacy & Security. ', linux: '' }) + 'It never uses the microphone, and never sends anything anywhere.'),
      group('Memory', [toggle('Remember songs', 'music.remember', { when: on, sub: 'To be on the beat right away the next time, at the speed you chose' }),
        row('Songs it knows', button('Forget all', () => ask('Forget all songs?', 'It has to find their beat again, and the speeds you chose are gone.', 'Forget', async () => { await attempt('forget'); poll(); })), { when: on, sub: () => String(live?.songs || 0) })],
        'It keeps the speed and the beats of each song, on this PC only, with a code in place of its name. ' + by({ mac: 'This works with Spotify and Apple Music.', else: `This needs a music app that tells ${OS()} what is playing, as many do.` })), mine];
  } },
  clock: { name: 'Clock & Weather', color: '#0a84ff', icon: '<circle cx="8" cy="8" r="5.8"/><path d="M8 4.6V8l2.2 1.6"/>', page: () => {
    const found = h('div'), input = h('input', { type: 'text', class: 'field', placeholder: 'Search for a town', autocomplete: 'off', 'aria-label': 'Town', style: 'width:210px' });
    let timer, round = 0;
    const look = async () => {
      const mine = ++round, a = input.value.trim().length > 1 ? await attempt('towns', { name: input.value }) : { towns: [] };
      if (mine !== round || !a) return;
      found.replaceChildren(...a.towns.map(t => h('button', { type: 'button', class: 'row pick', onclick: () => { found.replaceChildren(); input.value = ''; set('weather.town', t); } }, h('div', { class: 'name' }, t.name, h('span', { class: 'sub' }, t.region)))),
        ...(a.towns.length || input.value.trim().length < 2 ? [] : [h('div', { class: 'row none' }, 'No town with that name')]));
    };
    input.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(look, 350); });
    const w = () => S.weather, on = () => w().on;
    return [
      group('Clock', [choose('Time', 'clock.hours', [[24, '24-hour'], [12, '12-hour']]), choose('Date', 'clock.month_first', [[false, '22 Dec'], [true, 'Dec 22']])]),
      h('section', {}, h('h2', {}, 'Weather'), h('div', { class: 'group' }, toggle('Show the weather', 'weather.on'),
        row('Town', input, { when: on, sub: () => !w().town ? 'Pick one to get the weather' : [w().town.name + (w().town.region ? ', ' + w().town.region : ''), live?.weather.error ? ` (${live.weather.error})` : live?.weather.ready ? ` (${live.info.temp}° now)` : ''] }), found,
        choose('Temperature', 'weather.unit', [['C', '°C'], ['F', '°F']], { when: on })),
        h('p', { class: 'foot' }, 'Weather by ', h('a', { href: 'https://open-meteo.com/', target: '_blank', rel: 'noreferrer' }, 'Open-Meteo.com'), '. It gets the names you search for, your town\'s position and your internet address, and nothing else.'))];
  } },
  focus: { name: 'Focus Timer', color: '#ff9f0a', icon: '<circle cx="8" cy="9" r="5"/><path d="M8 9V6.4M6.4 1.8h3.2M12.2 4.6l.9-.9"/>', page: () => {
    const svg = h('span'); svg.innerHTML = '<svg viewBox="0 0 190 190"><circle class="track" cx="95" cy="95" r="88"/><circle class="part" cx="95" cy="95" r="88" pathLength="100" stroke-dasharray="100"/></svg>';
    const big = h('b'), what = h('small'), main = button('Start', () => act(live?.timer ? 'pause' : 'start'), 'main big'), skip = button('Skip', () => act('skip'), 'big'), stop = button('Stop', () => act('stop'), 'big');
    const act = async a => { await attempt('focus', { action: a }); setTimeout(poll, 60); };
    const ring = h('div', { class: 'ring', style: '--c:var(--accent)' }, svg, h('div', {}, big, what));
    updates.push(() => {
      const t = live?.timer, f = S.focus;
      big.textContent = t ? live.info.left : `${String(f.work).padStart(2, '0')}:00`;
      what.textContent = t ? `${t.phase === 'work' ? 'Focus' : 'Break'}, round ${t.round} of ${f.rounds}` : 'Ready when you are';
      svg.querySelector('.part').style.strokeDashoffset = t ? live.info.done : 0;
      ring.style.setProperty('--c', t?.phase === 'rest' ? 'var(--green)' : '#ff9f0a');
      main.textContent = !t ? 'Start' : t.paused ? 'Continue' : 'Pause'; skip.hidden = stop.hidden = !t;
    });
    return [h('div', { class: 'hero' }, ring, h('div', { class: 'end' }, main, skip, stop)),
      group(null, [popup('Focus for', 'focus.work', minutes([10, 15, 20, 25, 30, 45, 50, 60, 90])), popup('Break for', 'focus.rest', minutes([3, 5, 10, 15, 20, 30])),
        popup('Rounds', 'focus.rounds', [1, 2, 3, 4, 5, 6, 8].map(n => [n, String(n)]))], `${me()} shows the time left when you press Start, and tells you when to rest. The timer goes on if you change the screen. New lengths count from the next round.`)];
  } },
  notes: { name: 'Notes & Reminders', color: '#30b0c7', icon: '<path d="M3 3.5h10a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H7.5L4.5 14v-2.500H3a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zM5 6.300h6M5 8.700h4"/>', page: () => [
    group(null, [popup('Keep notes on the screen for', 'notes.seconds', seconds([5, 8, 12, 20, 30, 60, 120]))], `Send notes from the ${me()} page.`),
    group('Reminder', [toggle('Remind me to take a break', 'notes.remind', { sub: 'Counts while you are at the PC' }),
      popup('Every', 'notes.minutes', minutes([15, 20, 30, 45, 60, 90, 120, 180]), { when: () => S.notes.remind }),
      row('Message', field(() => S.notes.text, v => set('notes.text', v), { maxLength: 48 }), { when: () => S.notes.remind }),
      toggle('Also during games', 'notes.in_games', { sub: 'Otherwise it waits until you are done playing', when: () => S.notes.remind }),
      row('Try it', button('Show now', () => attempt('say', { text: S.notes.text }).then(() => toast('Shown on the screen'))), { when: () => S.notes.remind })])] },
  screen: { name: 'Screen', color: '#8e8e93', icon: '<circle cx="8" cy="8" r="2.800"/><path d="M8 1.800v1.200M8 13v1.200M1.800 8H3M13 8h1.200M3.600 3.600l.9.9M11.500 11.500l.9.9M12.400 3.600l-.9.9M4.500 11.500l-.9.9"/>', page: () => [
    h('div', { class: 'hero', style: 'padding:20px' }, h('div', { class: 'device', style: 'width:min(100%,300px)' }, h('div', { class: 'glass' }, h('canvas', { class: 'live', width: 512, height: 256 })))),
    group(null, [slider('Brightness', 'screen.brightness', 1, 100, v => v + '%'),
      toggle('Upside down', 'screen.flip', { sub: 'For a display mounted with its pins at the bottom' }), toggle('Dark on light', 'screen.invert', { sub: 'Lights most of the screen, which wears it out faster' })]),
    group('Night', [toggle('Dim at night', 'screen.night'), time('From', 'screen.night_from', { when: () => S.screen.night }), time('To', 'screen.night_to', { when: () => S.screen.night }),
      slider('Brightness at night', 'screen.night_brightness', 0, 100, v => v ? v + '%' : 'Off', { when: () => S.screen.night })]),
    group(null, [popup('Turn the screen off after', 'screen.off_minutes', minutes([5, 10, 15, 30, 60, 120, 0], 'Never'), { sub: 'When you are away. It lights up as soon as you are back', when: () => S.follow && S.sleep_minutes > 0 })],
      'Small OLED screens fade with use, so a dark screen lasts longer.')] },
  pico: { name: 'Pico', color: '#34c759', icon: '<rect x="4.500" y="1.800" width="7" height="12.400" rx="1.500"/><path d="M6.800 1.800v2h2.400v-2M2.800 5h1.700M2.800 8h1.700M2.800 11h1.700M11.500 5h1.700M11.500 8h1.700M11.500 11h1.700"/>', page: () => {
    const d = () => live?.device || {}, dot = h('span', { class: 'dot' }), say = h('span'), go = button('Install', () => attempt('install'), 'main');
    const busy = () => isBusy(d()), gone = wipe('Pico', 'wipe', 'If it does not run Grodd, hold BOOTSEL while you plug it in.');
    updates.push(() => {
      dot.className = 'dot' + (d().connected ? ' on' : d().error ? ' warn' : ''); say.textContent = d().connected ? 'Connected' : d().drive ? 'Ready for its firmware' : d().error ? 'Not answering' : 'Not connected';
      go.textContent = d().connected ? d().outdated ? 'Update' : 'Install again' : 'Install'; go.disabled = gone.disabled = busy();
      go.classList.toggle('main', !d().connected || d().outdated);
    });
    const wiping = { goodbye: 'Saying goodbye. Leave it plugged in.', waiting: 'Waiting for the Pico. If nothing happens, hold BOOTSEL while you plug it in.', copying: 'Wiping. This can take a minute or two. Leave it plugged in.', done: 'Wiped. It is empty now. Press Install to put Grodd back.' };
    return [group(null, [row('Raspberry Pi Pico W', h('span', {}, dot, say), { sub: () => d().connected ? `Firmware ${d().version} on ${d().port}` : d().error || 'Plug it in with a USB cable' }),
      row('Firmware', go, { sub: () => PROGRESS.pico(d()) || (d().outdated ? 'A newer version is ready' : d().connected ? 'Up to date' : 'Puts the companion on a new Pico') })],
      'The first time, hold the BOOTSEL button on the Pico while you plug it in, then press Install. Later updates need no button.'),
      group(null, [row('Wipe the Pico', gone, { sub: () => d().wiping && !(d().installing === 'done' && d().connected) && (wiping[d().installing] || d().installing) || 'Erases everything on it' })]),
      h('section', {}, h('h2', {}, 'Wiring'), h('div', { class: 'group' }, WIRES.pico.map(w => wire(...w))),
        h('p', { class: 'foot' }, 'For a 0.96 inch display with four pins. Unplug the USB cable first, and go by the names printed on your display, since the order varies.')),
      h('section', {}, h('h2', {}, 'Buttons, if you like'), h('div', { class: 'group' }, wire('Next screen', 'BOOTSEL on the Pico, or GP6, pin 9'), wire('Previous song', 'GP7, pin 10'), wire('Pause', 'GP8, pin 11'), wire('Next song', 'GP9, pin 12'), wire('Other side of each', 'GND, pin 8 or 13')),
        h('p', { class: 'foot' }, PRESSING), h('p', { class: 'foot' }, 'Next screen goes through the character, clock, weather, PC, focus timer, and back to the character. While there is music, one press swaps the character and the music player instead, and pressing again quickly goes on to the clock. Nothing else changes it. The weather is skipped until you pick a town. If the screen is dark, the first press only lights it up.'))];
  } },
  arduino: { name: 'Arduino', color: '#00979d', icon: '<path d="M8 8C6.900 6.300 5.900 5.300 4.600 5.300a2.700 2.700 0 0 0 0 5.400C5.900 10.700 6.900 9.700 8 8zM8 8c1.100-1.700 2.100-2.700 3.400-2.700a2.700 2.700 0 0 1 0 5.400C10.100 10.700 9.100 9.700 8 8zM3.700 8h1.800M10.500 8h1.800M11.400 7.100v1.800"/>', page: () => {
    const d = () => live?.arduino || { ports: [] }, dot = h('span', { class: 'dot' }), say = h('span'), go = button('Install', () => attempt('install_arduino'), 'main'), gone = wipe('Arduino', 'wipe_arduino', '');
    const busy = () => isBusy(d()), port = () => S.arduino.port, there = () => d().ports.some(p => p.port === port());
    const pick = ports();
    updates.push(() => {
      dot.className = 'dot' + (d().connected && d().display ? ' on' : d().connected || d().error ? ' warn' : '');
      say.textContent = busy() ? d().wiping ? 'Wiping' : 'Installing' : d().wiping && d().installing === 'done' && !d().connected ? 'Empty' : d().connected ? d().display ? 'Connected' : 'No display found' : d().error ? 'Not answering' : 'Not connected';
      go.textContent = d().connected ? d().outdated ? 'Update' : 'Install again' : 'Install'; go.disabled = gone.disabled = busy() || !there();
      go.classList.toggle('main', !d().connected || d().outdated);
    });
    const wiping = () => { const i = d().installing; return !d().wiping || !i || i === 'done' && d().connected ? 'Erases everything on it' : i === 'goodbye' ? 'Saying goodbye. Leave it plugged in.' : i === 'waiting' ? 'Getting ready. Leave it plugged in.' : i.startsWith('copying') ? `Wiping, ${i.slice(8)}%. Leave it plugged in.` : i === 'done' ? 'Wiped. It is empty now. Press Install to put Grodd back.' : i; };
    return [group(null, [row('Uno R3 or Nano', h('span', {}, dot, say), { sub: () => busy() ? '' : d().connected ? d().display ? `Program ${d().version} on ${port()}` : 'Check the four wires below' : d().error || (port() ? 'Plug it in with a USB cable' : 'Plug it in with a USB cable, then pick its port') }),
      row('Port', pick, { sub: 'The one that appears when you plug it in' }),
      row('Program', go, { sub: () => PROGRESS.arduino(d()) || (d().outdated ? 'A newer version is ready' : d().connected ? 'Up to date' : 'Puts Grodd on your Arduino') })],
      'Installing replaces the program that is on the Arduino now. Close the Arduino IDE first, since only one program can use the port.'),
      group(null, [row('Wipe the Arduino', gone, { sub: wiping })]),
      h('section', {}, h('h2', {}, 'Wiring'), h('div', { class: 'group' }, WIRES.arduino.map(w => wire(...w))),
        h('p', { class: 'foot' }, 'For a 0.96 inch display with four pins that takes 5 volts, which most do. If yours only says 3.3V, do not connect it: the Arduino sends 5 volts. Unplug the USB cable first, and go by the names printed on your display.')),
      h('section', {}, h('h2', {}, 'Buttons, if you like'), h('div', { class: 'group' }, wire('Next screen', 'D2'), wire('Previous song', 'D3'), wire('Pause', 'D4'), wire('Next song', 'D5'), wire('Other side of each', 'GND')),
        h('p', { class: 'foot' }, PRESSING), h('p', { class: 'foot' }, 'Next screen works like on the Pico. The Arduino is too small to draw Grodd itself, so this PC draws. When there is no PC, Grodd sleeps, and any button opens two games: Breakout and Grodd Run.'))];
  } },
  roam: { name: 'Desktop', color: '#30b0c7', icon: '<rect x="2" y="3" width="12" height="8.500" rx="1.500"/><path d="M5.500 14h5M8 11.500V14"/><ellipse cx="8" cy="7.200" rx="1.500" ry="2.500"/>', page: () => {
    const on = () => S.view === 'walk', now = () => live?.scene === 'away', go = button('Let him out', () => view(on() ? 'character' : 'walk'));
    updates.push(() => { go.textContent = on() ? 'Call him home' : 'Let him out'; });
    return [group(null, [row('Out for a walk', go, { sub: () => !on() ? `${me()} climbs out of his screen and walks around on your desktop` : now() ? 'He is out right now' : live?.playing ? 'He waits until you are done playing' : 'He goes out when nothing fills the screen' }),
        choose('Size', 'roam.size', [['small', 'Small'], ['medium', 'Medium'], ['large', 'Large']]),
        toggle('Climb on windows', 'roam.climb', { sub: 'Otherwise he stays at the bottom of the screen' }),
        toggle('Parkour', 'roam.parkour', { sub: 'Running jumps, somersaults, rolls, and up the sides of your windows' }),
        toggle('Climb on things in apps', 'roam.parts', { when: () => S.roam.climb, sub: 'Buttons, cards and pictures too. For this he looks at the screen around him' })],
        'It is the last screen that the first button on the board steps to, and one more press calls him home. Click him to pet him, drag him to pick him up, and right-click to send him home. During games and films in full screen he goes home by himself, and he keeps still while you work.'),
      group('Good to know', [row('What he sees', '', { sub: () => S.roam.climb && S.roam.parts ? 'Where your windows are, and the picture right around him, to find straight edges. It is forgotten at once: nothing is saved, read or sent.' : 'Only where your windows are, so he can stand on them. He does not look at what is in them.' })])];
  } },
  wear: { name: 'Themes', color: '#ff375f', icon: '<path d="M2 12.500h12M3.500 12.500C4 7 6.500 3.500 11 3.500c1.800 0 2.500 1.200 2.500 3M12.500 12.500C12.300 9 11.500 6.500 10 5"/><circle cx="13.500" cy="7.500" r="1"/>', page: () => {
    const now = h('div', { class: 'row' }, h('div', { class: 'name' }, h('span', {}, 'On right now'), h('span', { class: 'sub' })));
    updates.push(() => { const today = live?.theme || '', own = S.wear.theme === 'none' ? '' : S.wear.theme; now.hidden = !S.wear.calendar || today === own; now.querySelector('.sub').textContent = `${C.THEMES.find(x => x.name === today)?.label || ''}, because of the date`; });
    return [h('section', {}, h('h2', {}, 'What everyone wears'), h('div', { class: 'group' }, costumes()), h('p', { class: 'foot' }, 'A theme follows along to every screen, and everyone who shows up wears it too.')),
      group('Calendar', [toggle('Dress up for the holidays', 'wear.calendar', { sub: 'Switches to a fitting theme at Christmas, New Year, Easter, Midsummer, Halloween and more. The rest of the year it wears what you picked above.' }), now]),
      h('section', {}, h('h2', {}, 'Weather'), h('div', { class: 'group' },
        toggle('Match the weather outside', 'wear.outside', { sub: () => !S.wear.outside ? 'Rain on the screen when it rains outside' : S.weather.on && live?.weather.ready ? `${C.WEATHERS.find(x => x.name === live.air)?.label || ''} right now` : `${S.weather.on ? 'Pick a town' : 'Turn on the weather'} under Clock & Weather first. Until then it shows what you pick here.` }), airs()),
        h('p', { class: 'foot' }, 'Goes with any theme, or none. When it matches the weather outside, that goes before what you pick here.'))];
  } },
  themes: { name: 'Appearance', color: '#bf5af2', icon: '<path d="M8 2a6 6 0 1 0 0 12c1.300 0 1.500-.900 1.100-1.700-.500-1 .100-2 1.200-2H12a2 2 0 0 0 2-2C14 4.700 11.300 2 8 2zM5 8h.1M6.500 5h.1M10 5h.1"/>', page: () => {
    const T = () => S.theme, styles = [['windows', 'Windows'], ['macos', 'macOS'], ['material', 'Material You']];
    const press = (el, on) => { updates.push(() => el.setAttribute('aria-pressed', on())); return el; };
    const peek = s => { const i = () => h('i'); return h('span', { class: 'peek', 'data-style': s }, h('span', {}, [0, 1, 2, 3].map(() => h('span', {}, i()))), h('span', {}, [0, 1, 2].map(() => h('span', { class: 'r' }, i(), h('u'))))); };
    const swatch = (c, name) => press(h('button', { type: 'button', class: 'swatch', 'data-color': c, title: name, 'aria-label': name, onclick: () => set('theme.color', c) }), () => T().color === c);
    const any = h('input', { type: 'color', title: 'Your own colour', 'aria-label': 'Your own colour', oninput: () => set('theme.color', any.value) });
    updates.push(() => { if (T().color[0] === '#') any.value = T().color; });
    const scheme = (c, name) => press(h('button', { type: 'button', class: 'scheme', onclick: () => set('theme.color', c) }, h('span', { class: 'swatch', 'data-color': c }), name), () => T().color === c);
    return [h('section', {}, h('h2', {}, 'Style'), h('div', { class: 'group' }, h('div', { class: 'styles' }, styles.map(([s, name]) => press(h('button', { type: 'button', class: 'style', onclick: () => set('theme.style', s) }, peek(s), h('em', {}, name)), () => T().style === s))))),
      group('Colours', [choose('Light or dark', 'theme.mode', [['auto', 'Auto'], ['light', 'Light'], ['dark', 'Dark']]),
        row('Colour', h('div', { class: 'swatches' }, ['blue', 'teal', 'green', 'yellow', 'orange', 'red', 'pink', 'purple', 'graphite'].map(c => swatch(c, cap(c))), press(h('span', { class: 'swatch any' }, any), () => T().color[0] === '#'))),
        h('div', { class: 'row' }, scheme('nightcity', 'Night City'), scheme('vice', 'Vice'), scheme('overworld', 'Overworld')),
        toggle('Tint the whole window', 'theme.tint', { when: () => T().style !== 'material' && !Object.values(SCHEMES).includes(T().color) }),
        toggle('Match the game I\'m playing', 'theme.match', { sub: 'Night City in Cyberpunk, Vice in GTA, Overworld in Minecraft' })])];
  } },
  general: { name: 'General', color: '#8e8e93', icon: '<circle cx="8" cy="8" r="2"/><path d="M8 1.900v1.700M8 12.400v1.700M13.300 5l-1.500.8M4.200 10.200 2.700 11M13.300 11l-1.500-.8M4.200 5.800 2.700 5"/>', page: () => {
    const sw = h('input', { type: 'checkbox', class: 'switch', role: 'switch', onchange: async () => { const a = await attempt('login', { on: sw.checked }); if (a) take(a); else refresh(); } });
    updates.push(() => { sw.checked = login; });
    const u = () => live?.update || {}, act = button('Check for updates', () => {
      if (u().new && !u().installed) return window.open('https://github.com/groadydev/grodd/releases/latest');
      attempt(u().new ? 'update' : 'check').then(() => setTimeout(poll, 60));
    });
    updates.push(() => { act.textContent = u().new ? u().installed ? 'Update' : 'Download' : 'Check for updates'; act.setAttribute('aria-label', act.textContent + ', Grodd'); act.classList.toggle('main', !!u().new); act.disabled = !!u().step || away; });
    const said = { checking: 'Checking', downloading: 'Downloading', installing: 'Installing. The app opens again by itself.' };
    const news = h('div', { class: 'row news' }); let told;
    updates.push(() => { const t = u().new ? u().notes || '' : ''; if (t === told) return; told = t; news.hidden = !t; news.replaceChildren(...notes(t)); });
    return [group('Updates', [row('Grodd', act, { sub: () => said[u().step] || u().error || (u().new ? `Version ${u().new} is ready. You have ${u().version}` : `Version ${u().version || ''}${u().asked ? ', up to date' : ''}`) }), news]),
      group(null, [row(by({ windows: 'Start with Windows', else: 'Start when you log in' }), sw, { sub: 'In the background, without this window' })],
      `Closing this window does not stop ${me()}. ${TRAY()}.`),
      group('Privacy', [row('What stays on this PC', '', { sub: 'The names of open programs are only used here, to pick a scene. The sound of your music app is only used to find the beat, and songs are remembered on this PC only. Of a notification it only sees which app it is from, and of a call only that there is one. Nothing is kept or sent. Only the weather, checking for updates, and installing what a mod needs use the internet.' })]),
      group(null, [row('Guide', button('Show', welcome), { sub: 'How it works, and setting up an Arduino or Pico' }), row('Reset all settings', button('Reset', () => ask('Reset all settings?', 'Your lines, programs and town go back to how they were at the start, and the guide shows again.', 'Reset', async () => { const a = await attempt('reset'); if (a) { take(a); redraw(); welcome(); toast('Everything is back to the start'); } }), 'warn')),
        row('Quit Grodd', button('Quit', () => ask('Quit Grodd?', 'The one on your desk falls asleep until you start it again.', 'Quit', () => tell('quit'))))])];
  } }
};

// ------------------------------------------------------------------ sheets
function sheet(title, text, body, buttons) {
  $('sheet').replaceChildren(h('header', {}, h('b', {}, title), h('small', {}, text)), ...[body].flat().filter(Boolean), h('footer', {}, button('Cancel', () => $('sheet').close()), buttons));
  $('sheet').showModal();
}
// Empties a board, once you are sure.
const wipe = (name, what, more) => button('Wipe', () => { let sure = false; ask(`Wipe the ${name}?`, `Everything on it is erased, not only Grodd, and cannot be brought back. The ${name} itself still works, and your settings on this PC stay. ${more}`, 'Wipe', () => { sure = true; attempt(what).then(() => setTimeout(poll, 60)); }); mourn(() => sure); }, 'warn');
// Sad for as long as it asks. That ends by itself when it is not repeated.
function mourn(sure) {
  const on = () => { if (!document.hidden) attempt('mourn', { on: true }).then(() => setTimeout(poll, 60)); }, again = setInterval(on, 1000);
  on();
  $('sheet').addEventListener('close', () => { clearInterval(again); if (!sure()) attempt('mourn', { on: false }).then(() => setTimeout(poll, 60)); }, { once: true });
}
const ask = (title, text, yes, then) => sheet(title, text, null, button(yes, () => { $('sheet').close(); then(); }, 'main'));
$('sheet').addEventListener('click', e => { if (e.target === $('sheet')) $('sheet').close(); });
async function addProgram() {
  const a = await attempt('programs'); if (!a) return;
  const add = (exe, name) => { $('sheet').close(); if (S.programs.some(p => p.exe.toLowerCase() === exe.toLowerCase())) return toast('That one is already in the list'); set('programs', [...S.programs, { name, exe, scene: 'focused' }]); };
  const own = h('input', { type: 'text', class: 'field wide', placeholder: LIKE(), 'aria-label': 'File name' });
  const type = h('form', { style: 'padding:12px 18px 0;display:flex;gap:8px', onsubmit: e => { e.preventDefault(); const v = own.value.trim(); if (v) add(typed(v), cap(bare(v))); } }, own, h('button', { class: 'btn' }, 'Add'));
  sheet('Add a program', 'These are open right now.', [h('div', { class: 'list' }, h('div', { class: 'group' }, a.programs.map(p => h('button', { type: 'button', class: 'row pick', onclick: () => add(p.exe, cap(bare(p.exe))) }, h('div', { class: 'name' }, cap(bare(p.exe)), h('span', { class: 'sub' }, p.title)))))), type]);
}

async function addMusic() {
  const a = await attempt('sounds'); if (!a) return;
  const add = (exe, name) => { $('sheet').close(); if (S.music.apps.some(p => p.exe.toLowerCase() === exe.toLowerCase())) return toast('That one is already in the list'); set('music.apps', [...S.music.apps, { name, exe }]); };
  const name = exe => cap(bare(exe)), fresh = a.programs.filter(p => !p.known);
  const own = h('input', { type: 'text', class: 'field wide', placeholder: LIKE(), 'aria-label': 'File name' });
  const type = h('form', { style: 'padding:12px 18px 0;display:flex;gap:8px', onsubmit: e => { e.preventDefault(); const v = own.value.trim(); if (v) add(typed(v), name(v)); } }, own, h('button', { class: 'btn' }, 'Add'));
  sheet('Add a music app', fresh.length ? 'These use sound right now.' : 'Nothing else uses sound right now. Start your music and try again.', [fresh.length > 0 && h('div', { class: 'list' }, h('div', { class: 'group' }, fresh.map(p =>
    h('button', { type: 'button', class: 'row pick', onclick: () => add(p.exe, name(p.exe)) }, h('div', { class: 'name' }, name(p.exe), h('span', { class: 'sub' }, p.loud ? 'Making sound now' : 'Quiet')))))), type]);
}

// ----------------------------------------------------------------- the guide
// Shown the first time, and after a reset. It ends with setting up a board.
const LAST = 6;
const GUIDE = [
  () => ({ title: `Meet ${me()}`, text: 'A small companion for your desk that reacts to what you do on your PC. Here is how it works, in less than a minute.', scenes: [['boot', 3400], ['happy', 3000], ['calm', 1e9]] }),
  () => ({ title: 'It follows along', text: `${me()} dresses up for your games, nods to your music, concentrates while you work and falls asleep when you are away. All of that happens by itself.`, scenes: ['minecraft', 'music', 'focused', 'cyberpunk', 'asleep'] }),
  () => ({ title: there('roam') ? 'Seven screens' : 'Six screens', text: `The character, a music player, a clock, the weather, how your PC is doing${there('roam') ? ', a focus timer and a walk on your desktop' : ' and a focus timer'}. Switch on the ${me()} page, or with a button on the board. The weather needs a town first, under Clock & Weather.`, scenes: ['calm', 'player', 'clock', 'weather', 'pc', 'focus'] }),
  () => ({ title: 'Make it yours', text: `Under Themes there are ${C.THEMES.length} costumes and weather for the screen. The other pages have the rest: what it says, your music apps, reminders, and the look of this app.`, scenes: ['winter', 'pirate', 'halloween', 'space'].filter(n => C.THEMES.some(t => t.name === n)).map(theme => ['calm', 2800, { theme }]) }),
  () => ({ title: 'Do you have an Arduino or a Pico?', text: `${me()} lives on a small display on your desk, and one of these runs it.`, choices: true }),
  () => guide.board === 'pico' ? { title: 'Set up your Pico', text: 'Wire up the display with the USB cable unplugged. Then hold the BOOTSEL button on the Pico while you plug it into the PC, and press Install now.', board: 'pico' }
    : { title: 'Set up your Arduino', text: 'Wire up the display with the USB cable unplugged. Then plug in the Arduino, pick its port and press Install now. That replaces the program on it. Only use a display that takes 5 volts.', board: 'arduino' },
  () => ({ title: 'All set', text: `${guide.board ? '' : `You can use ${me()} in this window until you have a board. `}Closing the window does not stop ${me()}. ${TRAY()}. This guide is under General.`, scenes: [['happy', 1e9]] })
];
function guideFrame(t) {
  let i = 0, at = t - guide.since;
  const all = guide.scenes, total = all.reduce((n, s) => n + s[1], 0);
  const turn = Math.floor(at / total); at %= total;
  while (at >= all[i][1]) at -= all[i++][1];
  const [scene, , data] = all[i], from = i || turn ? all[(i + all.length - 1) % all.length][0] : null;
  return C.render(scene, t, { from: from === 'boot' ? null : from, since: at, local: at, data: { ...EXAMPLE, ...EXAMPLE_FOR(scene), ...(['player', 'music'].includes(scene) ? { ...C.SONG, pos: C.SONG.pos + at, beat: at, period: 560 } : {}), ...data } });
}
function welcome() { guide.board = ''; step(0); }
function leave() {
  $('welcome').hidden = true; $('side').inert = $('main').inert = false; guide.updates = []; guide.canvas = null;
  set('welcomed', true); show('companion');
}
function step(n) {
  const s = GUIDE[n](), was = updates, back = n === LAST ? guide.board ? n - 1 : n - 2 : n - 1;
  updates = [];
  const title = h('h1', { tabIndex: -1 }, s.title), body = [], ends = [];
  guide.canvas = s.scenes ? h('canvas', { width: 768, height: 384 }) : null;
  guide.scenes = (s.scenes || []).map(x => Array.isArray(x) ? x : [x, 3600]); guide.since = performance.now();
  if (s.scenes) body.push(h('div', { class: 'device' }, h('span', { class: 'glass' }, guide.canvas)));
  if (s.choices) {
    const choice = (board, name, sub) => h('button', { type: 'button', class: 'row pick', onclick: () => { guide.board = board; step(board ? n + 1 : LAST); } }, h('div', { class: 'name' }, name, h('span', { class: 'sub' }, sub)));
    body.push(h('div', { class: 'group' }, choice('arduino', 'Arduino', 'An Uno R3 or a Nano, copies included'), choice('pico', 'Raspberry Pi Pico W', 'The small green one with a BOOTSEL button'), choice('', 'Not yet', 'You can do this later, on the Arduino and Pico pages')));
  }
  if (s.board) {
    const pico = s.board === 'pico', d = () => (pico ? live?.device : live?.arduino) || { ports: [] };
    const ready = () => d().connected && !d().outdated && !isBusy(d()), there = () => pico || d().ports.some(p => p.port === S.arduino.port);
    const dot = h('span', { class: 'dot' }), say = h('span', {}), go = button('Install now', () => ready() ? step(LAST) : attempt(pico ? 'install' : 'install_arduino').then(() => setTimeout(poll, 60)), 'main big'), later = button('Later', () => step(LAST), 'big');
    body.push(h('div', { class: 'group' }, WIRES[s.board].map(w => wire(...w))), h('div', { class: 'group' }, !pico && row('Port', ports(), { sub: 'The one that appears when you plug it in' }), h('div', { class: 'row', role: 'status' }, h('span', {}, dot, say))));
    updates.push(() => {
      dot.className = 'dot' + (ready() ? pico || d().display ? ' on' : ' warn' : d().error ? ' warn' : '');
      say.textContent = PROGRESS[s.board](d()) || (ready() ? pico || d().display ? `Ready. ${me()} is awake` : 'Installed, but it finds no display. Check the four wires' : d().connected ? 'An older version is on it. Press Install now' : !there() ? 'Pick the port first' : 'Not installed yet');
      go.textContent = isBusy(d()) ? 'Installing' : ready() ? 'Continue' : 'Install now'; go.disabled = isBusy(d()) || !ready() && !there();
      later.hidden = ready();
    });
    ends.push(later, go);
  }
  if (!s.choices && !s.board) ends.push(n < 4 && button('Skip', () => step(4), 'big'), button(n === LAST ? 'Done' : n ? 'Continue' : 'Start', () => n === LAST ? leave() : step(n + 1), 'main big'));
  guide.updates = updates; updates = was;
  $('welcome').replaceChildren(h('div', { class: 'guide' }, title, h('p', {}, s.text), body, h('footer', {}, n > 0 ? button('Back', () => step(back), 'big') : h('span', {}),
    h('span', { class: 'dots', role: 'img', 'aria-label': `Step ${n + 1} of ${GUIDE.length}` }, GUIDE.map((_, i) => h('i', { class: i === n ? 'on' : '' }))), h('span', { class: 'end' }, ends))));
  $('welcome').hidden = false; $('welcome').scrollTop = 0; $('side').inert = $('main').inert = true;
  refresh(); title.focus();
}

// -------------------------------------------------------------- navigation
let current = 'companion', index = [];
/** Only Windows has a way out onto the desktop so far. */
const there = id => id !== 'roam' || sys === 'windows';
const ORDER = [['wear', 'roam', 'games', 'music', 'programs'], ['pc', 'notices', 'clock', 'focus', 'notes'], ['themes', 'screen', 'pico', 'arduino', 'general']];
function show(id, keep) {
  const top = keep ? $('main').scrollTop : 0;
  current = id; updates = [];
  const p = PAGES[id], page = h('div', { id: 'page' }, id !== 'companion' && h('h1', {}, p.name), p.page());
  if (keep) page.style.animation = 'none';
  $('page').replaceWith(page); refresh(); $('main').scrollTop = top;
  if (!keep) { history.replaceState(null, '', '#' + id); list(); lookForNew(); }
}
// The button there says Update right away when there is one.
const lookForNew = () => { if (current === 'general') api('look').catch(() => {}); };
addEventListener('focus', lookForNew);
function iconOf(p) { const i = h('span', { class: 'icon', style: `--c:${p.color}` }); i.innerHTML = `<svg viewBox="0 0 16 16">${p.icon}</svg>`; return i; }
function list() {
  const q = $('search').value.trim().toLowerCase(), item = (id, sub) => h('button', { type: 'button', 'data-id': sub ? '' : id, 'aria-current': id === current && !sub ? 'page' : 'false', onclick: () => open(id, sub) }, iconOf(PAGES[id].icon ? PAGES[id] : { ...PAGES.general, color: '#5e5ce6' }), h('span', {}, sub || PAGES[id].name, sub && h('small', {}, PAGES[id].name)));
  $('card').setAttribute('aria-current', current === 'companion' && !q ? 'page' : 'false');
  if (!q) { $('menu').replaceChildren(...ORDER.flatMap((g, i) => [...(i ? [h('hr')] : []), ...g.filter(there).map(id => item(id))])); return fresh(); }
  const hits = index.filter(([, name, words]) => words.includes(q)).slice(0, 12);
  $('menu').replaceChildren(...hits.length ? hits.map(([id, name]) => item(id, name)) : [h('div', { class: 'none' }, 'No settings found')]);
}
function open(id, name) {
  if (name) { const g = index.find(x => x[0] === id && x[1] === name)?.[3]; if (g) gameTab = g; }
  show(id);
  const el = name && [...document.querySelectorAll('.row')].find(r => r.dataset.name === name && !r.hidden);
  if (el) { el.scrollIntoView({ block: 'center' }); el.classList.add('found'); }
}
function learn() {                                         // what the search knows, read off the pages themselves
  const seen = new Set(), was = gameTab;
  for (const [id, p] of Object.entries(PAGES).filter(([id]) => there(id))) for (const g of id === 'games' ? [...OUTFITS, 'other'] : [null]) {
    if (g) gameTab = g;
    updates = []; const el = h('div', {}, p.page()); updates.forEach(u => u());
    for (const r of el.querySelectorAll('.row[data-name]')) {
      const name = r.dataset.name; if (seen.has(id + name)) continue; seen.add(id + name);
      index.push([id, name, `${name} ${r.querySelector('.sub').textContent} ${p.name}`.toLowerCase(), g]);
    }
  }
  gameTab = was; updates = [];
}
$('card').addEventListener('click', () => { $('search').value = ''; show('companion'); });
$('search').addEventListener('input', list);
document.addEventListener('keydown', e => {
  if ((e.ctrlKey || e.metaKey) && e.key === 'f') { e.preventDefault(); $('search').focus(); }
  if (e.key === 'Escape' && document.activeElement === $('search')) { $('search').value = ''; list(); }
});

// -------------------------------------------------------------------- start
let shownState, working = '';
async function poll() {
  if (document.hidden) return;
  try {
    const covered = live?.covered;
    live = await api('state', { pc: current === 'pc' }); mirror.hear(live);
    // Something finished installing, or Minecraft started.
    const now = JSON.stringify([live.jobs, live.crafting]);
    if (S && now !== working && !waiting) { if (working) take(await api('everything')); working = now; }
    if (covered && !live.covered) loop();
    if (S && live.view && !waiting) S.view = live.view; // a button can change it
    if (away) { away = false; take(await api('everything')); }
  } catch { away = true; }
  // What moves all the time is only for the picture, which draws itself.
  const state = JSON.stringify([away, S?.view, live], (k, v) => k === 'pos' || k === 'next' ? undefined : v);
  if (state === shownState) return;
  shownState = state;
  theme();
  $('cardstate').textContent = away ? 'Not running' : live.reason;
  refresh();
}
document.addEventListener('visibilitychange', () => { if (!document.hidden && S) { poll(); loop(); } });
addEventListener('focus', () => { if (S) { if (live) live.covered = false; loop(); poll(); } });
(async () => {
  take(await api('everything'));
  learn(); await poll();
  show(PAGES[location.hash.slice(1)] ? location.hash.slice(1) : 'companion');
  if (!S.welcomed) welcome();
  loop(); tell('ready');
  setInterval(poll, 500);
})().catch(e => { $('page').textContent = 'Something went wrong: ' + e.message; tell('ready'); });
