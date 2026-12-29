// Builds what is offered for download, for the system it runs on: npm run release
// Windows: an installer and a portable zip. macOS: a disk image for Apple silicon and Intel.
// Linux: a package for Debian and Ubuntu, for the kind of processor it is built on.
// All of them contain the license texts of everything that is built in. What the
// app brings along (libmpv, FFmpeg) has to be fetched or built first, see README.md.
// The result is in target/publish/files.
import { execFileSync, execSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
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
const runtime = join(root, 'src-tauri', MAC ? 'macos' : 'windows', 'runtime'); // made by build-mpv.mjs or build-mpv-windows.py
const SOUND_LIBRARY = '0.0.2-17eb91d'; // the version of Tauri's library for Linux, as it stands in the file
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
  // The same files in a folder, as the installer lays them out.
  const portable = join(work, 'portable');
  const folder = join(portable, 'Song Player');
  rmSync(portable, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  // Under the name it has when it is installed: by that, the app knows whether it is the default.
  cpSync(join(built, 'song-player.exe'), join(folder, 'song-player.exe'));
  for (const name of ['mpv', 'ffmpeg']) cpSync(join(root, 'src-tauri', 'resources', name), join(folder, name), { recursive: true });
  cpSync(licenses, join(folder, 'licenses'), { recursive: true });
  // The tar of Windows also writes zip files.
  run(join(process.env.SystemRoot, 'System32', 'tar.exe'), ['-a', '-c', '-f', join(files, `song-player-${version}-windows-x64-portable.zip`), '-C', portable, 'Song Player']);
  offerSource('windows');
}

/** Both kinds of processor need their part of Rust: rustup target add aarch64-apple-darwin x86_64-apple-darwin */
function forMac() {
  // With CI set, the Finder is not asked to arrange the window of the disk image.
  process.env.CI = 'true';
  build('app,dmg', '--target', 'universal-apple-darwin');
  const app = join(built, 'bundle', 'macos', 'Song Player.app');
  // A downloaded app with a broken signature is refused as damaged.
  run('codesign', ['--verify', '--deep', '--strict', app]);
  for (const file of ['MacOS/song-player', 'MacOS/ffmpeg', 'Frameworks/libmpv.dylib'].map(name => join(app, 'Contents', name))) {
    checkPaths(file);
    const kinds = run('lipo', ['-archs', file]).trim().split(' ');
    for (const kind of ['arm64', 'x86_64']) if (!kinds.includes(kind)) throw new Error(`${file} has no part for ${kind}.`);
  }
  // Where Tauri writes the names of types for an entry, macOS ignores the endings beside them.
  const kindsOfFile = JSON.parse(run('plutil', ['-extract', 'CFBundleDocumentTypes', 'json', '-o', '-', join(app, 'Contents', 'Info.plist')]));
  for (const { CFBundleTypeExtensions: endings, LSItemContentTypes: types } of kindsOfFile) {
    if (types && types.length < endings.length) throw new Error(`macOS would not offer the app for all of these: ${endings.join(', ')}. Give those Tauri has names for an entry of their own.`);
  }
  offer('.dmg', 'macos-universal.dmg');
  offerSource('macos');
}

/** Runs on the system it was built on and newer ones, so an older Ubuntu is the better place to build it. */
function forLinux() {
  build('deb');
  checkPaths(join(built, 'song-player'));
  const [folder] = readdirSync(bundles).filter(name => !name.endsWith('.deb'));
  const library = join(bundles, folder, 'data', 'usr', 'lib', 'Song Player', 'gstreamer-1.0', 'libgsttauriasset.so');
  const [version] = readFileSync(library, 'latin1').match(/\d+\.\d+\.\d+-[0-9a-f]{7}/) ?? [];
  if (version !== SOUND_LIBRARY) throw new Error(`Tauri brings its library for sounds in version ${version} now. Enter that as SOUND_LIBRARY, so that the list of licenses fits.`);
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

/** The licenses of libmpv and FFmpeg ask for their source in the same place as the app. */
function offerSource(system) {
  cpSync(join(runtime, 'source.tar'), join(files, `song-player-${version}-${system}-source-of-mpv-and-ffmpeg.tar`));
}

/** desktop.mjs replaces the paths of this computer in what the compiler writes. */
function checkPaths(program) {
  const text = readFileSync(program).toString('latin1').replaceAll('\0', '').toLowerCase();
  if (text.includes(homedir().toLowerCase())) throw new Error(`${program} contains the path of your user folder.`);
}

function collectLicenses() {
  const packages = [...new Map([
    ...rustPackages('song-player', root), ...webPackages(),
    ...(LINUX ? soundLibrary() : JSON.parse(readFileSync(join(runtime, 'licenses.json'), 'utf8'))),
  ].map(one => [`${one.name} ${one.version}`, one])).values()];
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
      'a file of its own beside this one. The installer was made with NSIS',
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

/**
 * Tauri puts a finished library of its own into the package for Linux, through which the
 * window plays sounds. Its source says what is in it. It is read outside of this repository,
 * where Cargo would take it for a part of the app.
 */
function soundLibrary() {
  const source = 'https://github.com/tauri-apps/tauri-gstreamer-plugin';
  const [version, commit] = SOUND_LIBRARY.split('-');
  const folder = mkdtempSync(join(tmpdir(), 'song-player-'));
  try {
    run('git', ['-c', 'advice.detachedHead=false', 'clone', '--quiet', '--depth', '1', '--branch', `gst-plugin-tauri-v${version}`, source, folder]);
    if (!run('git', ['rev-parse', 'HEAD'], { cwd: folder }).startsWith(commit)) throw new Error(`${source} has another source for version ${version} than the library was made from.`);
    // Its lock file names an older version of itself, which Cargo would not accept.
    run('cargo', ['update', '--quiet', '--workspace'], { cwd: folder });
    return [{ name: 'gst-plugin-tauri', version, license: 'MIT OR Apache-2.0', source, texts: textsIn(folder) }, ...rustPackages('gst-plugin-tauri', folder)];
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

/** What Cargo compiles into the package `name`, whose files are in `folder`. */
function rustPackages(name, folder) {
  const { packages } = JSON.parse(run('cargo', ['metadata', '--format-version', '1', '--locked', ...TARGETS.flatMap(target => ['--filter-platform', target])], { cwd: folder }));
  const used = new Set(run('cargo', ['tree', '-p', name, '--locked', ...TARGETS.flatMap(target => ['--target', target]), '-e', 'normal,no-proc-macro', '--prefix', 'none', '--format', '{p}'], { cwd: folder })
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
