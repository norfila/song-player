// Fetches libmpv for a build on macOS: node scripts/setup-mpv.mjs [archive]
// With an archive that is already on disk nothing is downloaded. Windows uses
// scripts/setup-mpv.ps1, Linux the libmpv of the system.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const release = 'v0.7.3';
const archive = `libmpv-libs_${release}_macos-universal-audio-encodersgpl.tar.gz`;
const url = `https://github.com/media-kit/libmpv-darwin-build/releases/download/${release}/${archive}`;
const sha256 = '4f9f11ce855eb8649e5099999199a2dd9986b9253bb7124284129fbd72e2a4f0';
// libmpv and everything it loads, except what belongs to macOS. The same names
// are in src-tauri/tauri.macos.conf.json, which puts them into the app.
const libraries = [
  'libmpv', 'libavcodec', 'libavfilter', 'libavformat', 'libavutil', 'libswresample', 'libswscale',
  'libmbedcrypto', 'libmbedtls', 'libmbedx509', 'libogg', 'libvorbis', 'libvorbisenc',
].map(name => `${name}.dylib`);
const destination = fileURLToPath(new URL('../src-tauri/resources/mpv/', import.meta.url));

if (process.platform !== 'darwin') {
  console.error(process.platform === 'win32'
    ? 'On Windows run scripts/setup-mpv.ps1 instead.'
    : 'On Linux the app uses the libmpv of the system (Ubuntu and Debian: sudo apt install libmpv2).');
  process.exit(1);
}

const run = (command, args) => execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
const work = mkdtempSync(join(tmpdir(), 'song-player-mpv-'));
try {
  let packed = process.argv[2];
  if (!packed) {
    console.log(`Downloading libmpv ${release} for macOS...`);
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Download failed: ${response.status} ${response.statusText}`);
    packed = join(work, archive);
    writeFileSync(packed, Buffer.from(await response.arrayBuffer()));
  }
  if (createHash('sha256').update(readFileSync(packed)).digest('hex') !== sha256) {
    throw new Error(`${packed} is not the expected archive (SHA-256 differs).`);
  }
  run('tar', ['-xzf', packed, '-C', work, '--strip-components', '1']);

  // The libraries name each other by @rpath and add folders of the machine they
  // were built on. Look beside each library instead: that works in the app, in
  // the tests and wherever else the folder is copied to.
  const changes = libraries.flatMap(name => ['-change', `@rpath/${name}`, `@loader_path/${name}`]);
  for (const name of libraries) {
    const library = join(work, name);
    run('install_name_tool', [...changes, library]);
    const itself = `@rpath/${name}`;
    const missing = run('otool', ['-L', '-arch', 'all', library]).split('\n')
      .filter(line => line.startsWith('\t')).map(line => line.trim().split(' ')[0])
      .filter(needed => needed !== itself && !/^\/(System|usr\/lib)\//.test(needed)
        && !libraries.includes(needed.replace(/^@loader_path\//, '')));
    if (missing.length) throw new Error(`${name} needs ${[...new Set(missing)].join(', ')}.`);
    // A changed library needs a new signature, or macOS refuses to load it.
    run('codesign', ['--force', '--sign', '-', library]);
  }
  mkdirSync(destination, { recursive: true });
  for (const name of libraries) copyFileSync(join(work, name), join(destination, name));
  console.log(`libmpv ${release} is ready: ${libraries.length} libraries in ${destination}`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
