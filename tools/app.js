// Builds the Windows app and puts "Desktop Companion.exe" in the project folder.
//
//     node tools/app.js               the app
//     node tools/app.js --installer   its installer, "Desktop Companion Setup.exe"
//
// The installer needs Inno Setup 6.6 or later: winget install JRSoftware.InnoSetup
const fs = require('fs'), os = require('os'), path = require('path');
const { execFileSync } = require('child_process');
const root = path.join(__dirname, '..'), app = path.join(root, 'app');
const fail = text => { console.error(text); process.exit(1); };

// Leave the names of this PC's folders out of the program, and Microsoft's C++ runtime in it.
const flags = [[os.homedir(), '~'], [root, '.']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`).concat('-Ctarget-feature=+crt-static');
execFileSync('cargo', ['build', '--release'], { cwd: app, stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') } });

if (process.argv.includes('--installer')) {
  const inno = [path.join(process.env.LOCALAPPDATA, 'Programs'), process.env['ProgramFiles(x86)'], process.env.ProgramFiles]
    .map(p => path.join(p, 'Inno Setup 6', 'ISCC.exe')).find(fs.existsSync);
  if (!inno) fail('Install Inno Setup first: winget install JRSoftware.InnoSetup');
  execFileSync(inno, ['/Qp', path.join(app, 'installer.iss')], { stdio: 'inherit' });
  console.log(`Built ${path.join(root, 'Desktop Companion Setup.exe')}`);
} else {
  const out = path.join(root, 'Desktop Companion.exe');
  try { fs.copyFileSync(path.join(app, 'target/release/Desktop-Companion.exe'), out); }
  catch (e) { if (e.code !== 'EBUSY' && e.code !== 'EPERM') throw e; fail('Quit Desktop Companion first, then run this again.'); }
  console.log(`Built ${out}`);
}
