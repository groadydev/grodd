// Builds the app for the system this runs on, and puts it in the project folder.
//
//     node tools/app.js               the app: Grodd.exe, grodd or Grodd.app
//     node tools/app.js --installer   what people download: "Grodd Setup.exe" on Windows,
//                                     a package like grodd_arm64.deb on Linux, Grodd.dmg on a Mac
//
// On Windows the installer needs Inno Setup 6.6 or later: winget install JRSoftware.InnoSetup
// On Linux the app needs libwebkit2gtk-4.1-dev. On a Mac it needs both of Rust's targets:
// rustup target add aarch64-apple-darwin x86_64-apple-darwin
const fs = require('fs'), os = require('os'), path = require('path');
const { execFileSync } = require('child_process');
const root = path.join(__dirname, '..'), app = path.join(root, 'app');
const fail = text => { console.error(text); process.exit(1); };
const run = (...a) => execFileSync(a[0], a.slice(1), { stdio: 'inherit' });
const installer = process.argv.includes('--installer');
const version = /^version = "(.+)"/m.exec(fs.readFileSync(path.join(app, 'Cargo.toml'), 'utf8'))[1];

// Leave the names of this PC's folders out of the program, and on Windows Microsoft's C++ runtime in it.
const flags = [[os.homedir(), '~'], [root, '.']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`).concat(process.platform === 'win32' ? '-Ctarget-feature=+crt-static' : []);
const cargo = (...more) => execFileSync('cargo', ['build', '--release', ...more], { cwd: app, stdio: 'inherit', env: { ...process.env, MACOSX_DEPLOYMENT_TARGET: '14.5', CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') } });
const built = (file, target = '') => path.join(app, 'target', target, 'release', file);

({ win32: windows, linux, darwin: mac })[process.platform]();

function linux() {
  cargo();
  if (!installer) { fs.copyFileSync(built('Grodd'), path.join(root, 'grodd')); return console.log(`Built ${path.join(root, 'grodd')}`); }
  const arch = { x64: 'amd64', arm64: 'arm64' }[process.arch] || fail(`There is no package for ${process.arch}`);
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'grodd-')), out = path.join(root, `grodd_${arch}.deb`);
  const put = (from, to, mode = 0o644) => { const at = path.join(work, to); fs.mkdirSync(path.dirname(at), { recursive: true }); fs.copyFileSync(from, at); fs.chmodSync(at, mode); };
  const extra = name => path.join(app, 'linux', name);
  put(built('Grodd'), 'usr/bin/grodd', 0o755);
  put(extra('grodd.desktop'), 'usr/share/applications/grodd.desktop');
  put(extra('60-grodd.rules'), 'usr/lib/udev/rules.d/60-grodd.rules');
  put(path.join(root, 'images/icon.png'), 'usr/share/icons/hicolor/256x256/apps/grodd.png');
  put(path.join(root, 'LICENSE'), 'usr/share/doc/grodd/copyright');
  put(extra('postinst'), 'DEBIAN/postinst', 0o755);
  const size = Math.ceil(fs.statSync(built('Grodd')).size / 1024) + 60;
  fs.writeFileSync(path.join(work, 'DEBIAN/control'), `Package: grodd
Version: ${version}
Architecture: ${arch}
Maintainer: groadydev <135523279+groadydev@users.noreply.github.com>
Installed-Size: ${size}
Depends: libc6 (>= 2.35), libgtk-3-0 | libgtk-3-0t64, libwebkit2gtk-4.1-0, curl, pulseaudio-utils
Recommends: pkexec, udisks2, xdg-utils
Section: utils
Priority: optional
Homepage: https://github.com/groadydev/grodd
Description: A small companion for your desk
 Grodd lives on a small display, run by an Arduino or a Raspberry Pi Pico W, and
 reacts to what you do on your computer.
`);
  fs.chmodSync(work, 0o755);
  run('dpkg-deb', '--root-owner-group', '--build', work, out);
  fs.rmSync(work, { recursive: true });
  console.log(`Built ${out}`);
}

function mac() {
  const kinds = ['aarch64-apple-darwin', 'x86_64-apple-darwin'], bundle = path.join(root, 'Grodd.app'), inside = p => path.join(bundle, 'Contents', p);
  cargo(...kinds.flatMap(k => ['--target', k]));
  fs.rmSync(bundle, { recursive: true, force: true });
  for (const d of ['MacOS', 'Resources']) fs.mkdirSync(inside(d), { recursive: true });
  run('lipo', '-create', '-output', inside('MacOS/Grodd'), ...kinds.map(k => built('Grodd', k)));
  fs.writeFileSync(inside('Info.plist'), fs.readFileSync(path.join(app, 'mac/Info.plist'), 'utf8').replaceAll('VERSION', version));
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'grodd-')), icons = path.join(work, 'Grodd.iconset');
  fs.mkdirSync(icons);
  for (const s of [16, 32, 128, 256]) for (const x of [1, 2]) if (s * x <= 256) execFileSync('sips', ['-z', s * x, s * x, path.join(root, 'images/icon.png'), '--out', path.join(icons, `icon_${s}x${s}${x === 2 ? '@2x' : ''}.png`)]);
  run('iconutil', '-c', 'icns', '-o', inside('Resources/Grodd.icns'), icons);
  // Without an account at Apple it is only signed as itself, so macOS asks before the first start.
  run('codesign', '--force', '--sign', '-', bundle);
  console.log(`Built ${bundle}`);
  if (installer) {
    const disk = path.join(work, 'disk'), out = path.join(root, 'Grodd.dmg');
    fs.mkdirSync(disk);
    run('ditto', bundle, path.join(disk, 'Grodd.app'));
    fs.symlinkSync('/Applications', path.join(disk, 'Applications'));
    run('hdiutil', 'create', '-volname', 'Grodd', '-srcfolder', disk, '-format', 'UDZO', '-ov', out);
    console.log(`Built ${out}`);
  }
  fs.rmSync(work, { recursive: true });
}

function windows() {
  cargo();
  if (installer) {
    const inno = [path.join(process.env.LOCALAPPDATA, 'Programs'), process.env['ProgramFiles(x86)'], process.env.ProgramFiles]
      .map(p => path.join(p, 'Inno Setup 6', 'ISCC.exe')).find(fs.existsSync);
    if (!inno) fail('Install Inno Setup first: winget install JRSoftware.InnoSetup');
    run(inno, '/Qp', path.join(app, 'installer.iss'));
    return console.log(`Built ${path.join(root, 'Grodd Setup.exe')}`);
  }
  const out = path.join(root, 'Grodd.exe');
  try { fs.copyFileSync(built('Grodd.exe'), out); }
  catch (e) { if (e.code !== 'EBUSY' && e.code !== 'EPERM') throw e; fail('Quit Grodd first, then run this again.'); }
  console.log(`Built ${out}`);
}
