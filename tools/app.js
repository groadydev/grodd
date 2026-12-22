// Builds the Windows app and puts "Desktop Companion.exe" in the project folder.
const fs = require('fs'), os = require('os'), path = require('path');
const { execFileSync } = require('child_process');
const root = path.join(__dirname, '..'), app = path.join(root, 'app');
// Leave the names of this PC's folders out of the program.
const flags = [[os.homedir(), '~'], [root, '.']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`);
execFileSync('cargo', ['build', '--release'], { cwd: app, stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') } });
const out = path.join(root, 'Desktop Companion.exe');
try { fs.copyFileSync(path.join(app, 'target/release/Desktop-Companion.exe'), out); }
catch (e) { if (e.code !== 'EBUSY' && e.code !== 'EPERM') throw e; console.error('Quit Desktop Companion first, then run this again.'); process.exit(1); }
console.log(`Built ${out}`);
