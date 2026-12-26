// Compila el motor y lo deja en core/bin/<sistema>-<arquitectura>, de donde lo toma electron-builder.
const { execFileSync } = require('node:child_process'), fs = require('node:fs'), path = require('node:path');
const T = { linux: { x64: null }, win32: { x64: null }, darwin: { x64: 'x86_64-apple-darwin', arm64: 'aarch64-apple-darwin' } }[process.platform], name = { linux: 'linux', win32: 'win', darwin: 'mac' }[process.platform], exe = `hz404-core${process.platform === 'win32' ? '.exe' : ''}`;
for (const [arch, target] of Object.entries(T)) {
  if (target && process.env.CI) execFileSync('rustup', ['target', 'add', target], { stdio: 'inherit' });
  execFileSync('cargo', ['build', '--release', '--locked', ...(target ? ['--target', target] : [])], { cwd: __dirname, stdio: 'inherit' });
  const out = path.join(__dirname, 'bin', `${name}-${arch}`); fs.mkdirSync(out, { recursive: true }); fs.copyFileSync(path.join(__dirname, 'target', target || '', 'release', exe), path.join(out, exe));
}
