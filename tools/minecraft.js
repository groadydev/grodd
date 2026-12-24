// Builds mods/minecraft/grodd.jar, the same file for every mod loader. Needs a JDK.
// Run: node tools/minecraft.js
const fs = require('fs'), path = require('path'), os = require('os'), { execFileSync } = require('child_process');
const at = path.join(__dirname, '../mods/minecraft'), jdk = process.env.JAVA_HOME ? path.join(process.env.JAVA_HOME, 'bin') + path.sep : '';
const all = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? all(path.join(d, e.name)) : path.join(d, e.name)).sort();
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'grodd-jar-')), stubs = path.join(tmp, 'stubs'), out = path.join(tmp, 'out');
try {
  // Java 8, for the oldest versions of Minecraft. The newest runs it just as well.
  const compile = (to, from, ...more) => execFileSync(jdk + 'javac', ['--release', '8', '-Xlint:-options', '-encoding', 'UTF-8', '-d', to, ...more, ...all(path.join(at, from))], { stdio: 'inherit' });
  compile(stubs, 'stubs'); compile(out, 'src', '-cp', stubs);
  fs.cpSync(path.join(at, 'files'), out, { recursive: true });
  // The same date every time, so the file only changes when the mod does.
  execFileSync(jdk + 'jar', ['--create', '--no-manifest', '--date=2026-01-01T00:00:00Z', '--file', path.join(at, 'grodd.jar'), '-C', out, '.'], { stdio: 'inherit' });
  console.log(`grodd.jar, ${fs.statSync(path.join(at, 'grodd.jar')).size} bytes`);
} finally { fs.rmSync(tmp, { recursive: true, force: true }); }
