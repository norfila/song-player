// Builds what is offered for download, for the system it runs on: npm run release
// Windows: an installer. macOS: a disk image for Apple silicon and Intel.
// Linux: a package for Debian and Ubuntu, for the kind of processor it is built on.
// All of them contain the license texts of everything that is built in. What the
// app brings along (libmpv, FFmpeg) has to be fetched first, see README.md.
// The result is in target/publish/files. Nothing is uploaded.
import { execFileSync, execSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';

const MAC = process.platform === 'darwin';
const LINUX = process.platform === 'linux';
const TARGETS = MAC ? ['aarch64-apple-darwin', 'x86_64-apple-darwin'] : {
  'win32 x64': ['x86_64-pc-windows-msvc'],
  'linux x64': ['x86_64-unknown-linux-gnu'],
  'linux arm64': ['aarch64-unknown-linux-gnu'],
}[`${process.platform} ${process.arch}`];
if (!TARGETS) throw new Error('This builds the files for Windows on x64, for macOS or for Linux on x64 or ARM, and has to run there.');

const root = resolve(import.meta.dirname, '..');
const work = join(root, 'target', 'publish');
const licenses = join(work, 'licenses');
const files = join(work, 'files');
const built = join(work, MAC ? 'universal-apple-darwin' : '', 'release');
const bundles = join(built, 'bundle', MAC ? 'dmg' : LINUX ? 'deb' : 'nsis');
const { version } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const run = (program, args, options = {}) => execFileSync(program, args, { cwd: root, encoding: 'utf8', maxBuffer: 1e9, ...options });

// Emptied first, so that nothing from an earlier build is taken for a new file.
for (const folder of [licenses, files, bundles]) {
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
}
collectLicenses();
if (MAC) forMac();
else if (LINUX) forLinux();
else forWindows();
console.log(readdirSync(files).map(name => join('target', 'publish', 'files', name)).join('\n'));

function forWindows() {
  build('nsis');
  checkPaths(join(built, 'song-player.exe'));
  offer('-setup.exe', 'windows-x64-setup.exe');
}

/** Both kinds of processor need their part of Rust: rustup target add aarch64-apple-darwin x86_64-apple-darwin */
function forMac() {
  // With CI set, the Finder is not asked to arrange the window of the disk image.
  process.env.CI = 'true';
  build('app,dmg', '--target', 'universal-apple-darwin');
  const app = join(built, 'bundle', 'macos', 'Song Player.app');
  const program = join(app, 'Contents', 'MacOS', 'song-player');
  checkPaths(program);
  // A downloaded app with a broken signature is refused as damaged.
  run('codesign', ['--verify', '--deep', '--strict', app]);
  const libraries = join(app, 'Contents', 'Frameworks');
  for (const file of [program, ...readdirSync(libraries).map(name => join(libraries, name))]) {
    const kinds = run('lipo', ['-archs', file]).trim().split(' ');
    for (const kind of ['arm64', 'x86_64']) if (!kinds.includes(kind)) throw new Error(`${file} has no part for ${kind}.`);
  }
  // Where Tauri writes the names of types for an entry, macOS ignores the endings beside them.
  const kindsOfFile = JSON.parse(run('plutil', ['-extract', 'CFBundleDocumentTypes', 'json', '-o', '-', join(app, 'Contents', 'Info.plist')]));
  for (const { CFBundleTypeExtensions: endings, LSItemContentTypes: types } of kindsOfFile) {
    if (types && types.length < endings.length) throw new Error(`macOS would not offer the app for all of these: ${endings.join(', ')}. Give those Tauri has names for an entry of their own.`);
  }
  offer('.dmg', 'macos-universal.dmg');
}

/** Runs on the system it was built on and newer ones, so an older Ubuntu is the better place to build it. */
function forLinux() {
  build('deb');
  checkPaths(join(built, 'song-player'));
  offer('.deb', `linux-${process.arch}.deb`);
}

function build(kinds, ...options) {
  const config = join(work, 'licenses.json');
  const resources = Object.fromEntries(readdirSync(licenses).map(name => [`../target/publish/licenses/${name}`, `licenses/${name}`]));
  writeFileSync(config, JSON.stringify({ bundle: { resources } }));
  run(process.execPath, [join(root, 'scripts', 'desktop.mjs'), 'build', '--bundles', kinds, ...options, '--config', config],
    { stdio: 'inherit', env: { ...process.env, CARGO_TARGET_DIR: work } });
}

/** Puts the package Tauri has made among the files, under the name it is offered with. */
function offer(ending, name) {
  const [made] = readdirSync(bundles).filter(file => file.endsWith(ending));
  cpSync(join(bundles, made), join(files, `song-player-${version}-${name}`));
}

/** desktop.mjs replaces the paths of this computer in what the compiler writes. */
function checkPaths(program) {
  const text = readFileSync(program).toString('latin1').replaceAll('\0', '').toLowerCase();
  if (text.includes(homedir().toLowerCase())) throw new Error(`${program} contains the path of your user folder.`);
}

function collectLicenses() {
  const packages = [...rustPackages(), ...webPackages(), ...(MAC ? libraries() : [])];
  const missing = packages.filter(({ texts }) => !texts.length).map(({ name }) => name);
  if (missing.length) throw new Error(`No license text for: ${missing.join(', ')}`);
  // Many packages have the same text; it is printed once, below all their names.
  const users = new Map();
  for (const { name, version, texts } of packages) {
    for (const { name: file, text } of texts) users.set(text, [...(users.get(text) ?? []), `${name} ${version} (${file})`]);
  }
  const line = '='.repeat(78);
  writeFileSync(join(licenses, 'THIRD-PARTY-LICENSES.txt'), [
    'Song Player is built with what is listed here. Where a package offers a choice',
    'of licenses, the texts it comes with are included. The Rust standard library has',
    MAC || LINUX ? 'a file of its own beside this one.' : [
      'a file of its own beside this one. The texts for libmpv and FFmpeg are in the',
      'folders "mpv" and "ffmpeg" of the app. The installer was made with NSIS',
      '(https://nsis.sourceforge.io).',
    ].join('\n'), '',
    ...packages.map(({ name, version, license, source }) => `${name} ${version}: ${license}${source ? `, ${source}` : ''}`), '',
    ...[...users].flatMap(([text, names]) => [line, ...names, line, '', text, '']),
  ].join('\n'));
  cpSync(join(run('rustc', ['--print', 'sysroot']).trim(), 'share', 'doc', 'rust', 'COPYRIGHT-library.html'), join(licenses, 'RUST-STANDARD-LIBRARY.html'));
  cpSync(join(root, 'LICENSE'), join(licenses, 'LICENSE.txt'));
  cpSync(join(root, 'THIRD_PARTY_NOTICES.md'), join(licenses, 'THIRD_PARTY_NOTICES.md'));
  console.log(`License texts of ${packages.length} packages collected.`);
}

function rustPackages() {
  const { packages } = JSON.parse(run('cargo', ['metadata', '--format-version', '1', '--locked', ...TARGETS.flatMap(target => ['--filter-platform', target])]));
  const used = new Set(run('cargo', ['tree', '-p', 'song-player', '--locked', ...TARGETS.flatMap(target => ['--target', target]), '-e', 'normal,no-proc-macro', '--prefix', 'none', '--format', '{p}'])
    .split('\n').filter(Boolean).map(line => line.split(' ').slice(0, 2).join(' ')));
  const folders = Object.fromEntries(packages.map(({ name, manifest_path }) => [name, dirname(manifest_path)]));
  return packages.filter(({ name, version, source }) => source && used.has(`${name} v${version}`)).map(({ name, version, license, repository }) => {
    const own = textsIn(folders[name], name.endsWith('-sys') && !name.startsWith('windows'));
    return { name, version, license, source: repository, texts: own.length ? own : textsFor(name, license, repository, folders) };
  });
}

/** For packages that name their license but come without its text. */
function textsFor(name, license, repository, folders) {
  // The same people offer another package of ours with the text in it.
  const relative = { block: 'objc', dispatch: 'objc', malloc_buf: 'objc', 'libappindicator-sys': 'libappindicator' }[name];
  if (relative) return textsIn(folders[relative]);
  if (name.startsWith('webview2-com')) return [...kept('webview2-com'), ...kept('webview2-loader')];
  if (repository === 'https://github.com/madsmtm/objc2') return kept('objc2-mit');
  return kept(license.split(' OR ').includes('Apache-2.0') ? 'apache-2.0' : name);
}

function webPackages() {
  const paths = execSync('npm ls --omit=dev --all --parseable', { cwd: root, encoding: 'utf8' }).split('\n').map(line => line.trim()).filter(line => line.includes('node_modules'));
  return paths.map(path => {
    const { name, version, license, homepage } = JSON.parse(readFileSync(join(path, 'package.json'), 'utf8'));
    return { name, version, license, source: homepage, texts: textsIn(path) };
  }).filter(({ name }) => name !== 'typescript'); // only named as a peer, for its types
}

/** What setup-mpv.mjs puts into the Mac app. Other systems have these texts elsewhere. */
function libraries() {
  const source = 'https://github.com/media-kit/libmpv-darwin-build/tree/v0.7.3';
  return [
    ['mpv', '0.36.0', 'LGPL-2.1-or-later', 'src-tauri/resources/mpv/LICENSE.LGPL.txt'],
    ['FFmpeg', '6.0', 'LGPL-3.0-or-later', 'scripts/license-texts/lgpl-3.0.txt', 'LICENSE'],
    ['Mbed TLS', '3.4.1', 'Apache-2.0', 'scripts/license-texts/apache-2.0.txt'],
    ['libogg', '1.3.5', 'BSD-3-Clause', 'scripts/license-texts/libogg.txt'],
    ['libvorbis', '1.3.7', 'BSD-3-Clause', 'scripts/license-texts/libvorbis.txt'],
  ].map(([name, version, license, ...paths]) => ({
    name, version, license, source,
    texts: paths.every(path => existsSync(join(root, path))) ? paths.map(path => ({ name: 'license', text: readFileSync(join(root, path), 'utf8').trim() })) : [],
  }));
}

/** The license texts in a folder; `deep` also looks at the C code that some packages bring along. */
function textsIn(folder, deep = false) {
  return readdirSync(folder, { recursive: deep, withFileTypes: true })
    .filter(entry => entry.isFile() && /^(licen[cs]e|copying|notice|unlicense|copyright)([-_.]|$)/i.test(entry.name))
    .map(entry => join(entry.parentPath, entry.name)).sort()
    .map(path => ({ name: relative(folder, path).replaceAll('\\', '/'), text: readFileSync(path, 'utf8').replaceAll('\r', '').trim() }));
}

function kept(name) {
  return [{ name: 'license', text: readFileSync(join(root, 'scripts', 'license-texts', `${name}.txt`), 'utf8').trim() }];
}
