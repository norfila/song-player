// Builds libmpv and the program ffmpeg for the Mac app, for Apple silicon and
// Intel in one file each: node scripts/build-mpv.mjs
// Both come from the same sources and only handle sound. They have no network
// code, and FFmpeg writes nothing but FLAC and WAV. mpv itself insists on libass
// for subtitles and text on the screen; mpv-sound-only.patch takes that out.
// Needs Xcode's command line tools and Python 3.10 or newer; the one that comes
// with those tools is older. The sources and three small build tools are fetched
// from their makers and checked against known checksums.
// The result is in src-tauri/macos/runtime, with the license texts and the source
// that has to be offered together with the app.
// Windows uses scripts/setup-mpv.ps1 and scripts/setup-ffmpeg.ps1, Linux the
// packages of the system.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { availableParallelism, homedir } from 'node:os';
import { extname, join, normalize, resolve } from 'node:path';

const SOURCES = {
  ffmpeg: { name: 'FFmpeg', version: '6.1.7', source: 'https://ffmpeg.org/releases/ffmpeg-6.1.7.tar.xz', sha256: 'bda602e66efa78163a8c6d3280b984f75e680d6fe4d521761fa8d72c816e2e08', license: 'COPYING.LGPLv2.1' },
  mpv: { name: 'mpv', version: '0.36.0', source: 'https://github.com/mpv-player/mpv/archive/refs/tags/v0.36.0.tar.gz', sha256: '29abc44f8ebee013bb2f9fe14d80b30db19b534c679056e4851ceadf5a5e8bf6', license: 'LICENSE.LGPL' },
};
const KINDS = ['arm64', 'x86_64'];

if (process.platform !== 'darwin') throw new Error('Only the Mac app needs this. See README.md for the other systems.');

const root = resolve(import.meta.dirname, '..');
const work = join(root, 'target', 'mpv');
const result = join(root, 'src-tauri', 'macos', 'runtime');
const macOS = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.macos.conf.json'), 'utf8')).bundle.macOS.minimumSystemVersion;
const jobs = process.env.CARGO_BUILD_JOBS ?? String(availableParallelism());
const env = { ...process.env, MACOSX_DEPLOYMENT_TARGET: macOS, PATH: `${join(work, 'tools', 'bin')}:${process.env.PATH}` };
const run = (program, args, options = {}) => execFileSync(program, args, { encoding: 'utf8', env, maxBuffer: 1e9, stdio: ['ignore', 'pipe', 'inherit'], ...options });

mkdirSync(join(work, 'downloads'), { recursive: true });
for (const name of Object.keys(SOURCES)) await unpack(name);
run('patch', ['-d', join(work, 'mpv'), '-p1', '-i', join(root, 'scripts', 'mpv-sound-only.patch')]);
run('python3', ['-m', 'venv', join(work, 'tools')]);
run('pip', ['install', '--quiet', '--disable-pip-version-check', '--only-binary', ':all:', '--require-hashes', '-r', join(root, 'scripts', 'build-mpv-tools.txt')]);

for (const kind of KINDS) {
  console.log(`FFmpeg and libmpv for ${kind} ...`);
  buildFfmpeg(kind);
  buildMpv(kind);
}
rmSync(result, { recursive: true, force: true });
mkdirSync(result, { recursive: true });
bothKinds('libmpv.dylib', kind => join(work, kind, 'mpv', 'libmpv.2.dylib'));
bothKinds('ffmpeg', kind => join(work, kind, 'ffmpeg', 'ffmpeg'));
// Tauri asks for the program under a name for each kind of Mac.
for (const kind of ['aarch64', 'x86_64', 'universal']) symlinkSync('ffmpeg', join(result, `ffmpeg-${kind}-apple-darwin`));
writeFileSync(join(result, 'licenses.json'), JSON.stringify(Object.keys(SOURCES).map(licenses)));
// Without the name of the user, which tar would write beside every file.
run('tar', ['--no-mac-metadata', '--numeric-owner', '--uid', '0', '--gid', '0', '-cf', join(result, 'source.tar'),
  '-C', join(work, 'downloads'), ...Object.keys(SOURCES).map(archiveOf),
  '-C', join(root, 'scripts'), 'build-mpv.mjs', 'build-mpv-tools.txt', 'mpv-sound-only.patch']);
console.log(`Ready in ${result}`);

function archiveOf(name) {
  return `${name}-${SOURCES[name].version}.tar${extname(SOURCES[name].source)}`;
}

async function unpack(name) {
  const { source: url, sha256 } = SOURCES[name];
  const archive = join(work, 'downloads', archiveOf(name));
  if (!existsSync(archive)) {
    console.log(`Fetching ${url}`);
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Download failed: ${response.status} ${response.statusText}`);
    writeFileSync(archive, Buffer.from(await response.arrayBuffer()));
  }
  if (createHash('sha256').update(readFileSync(archive)).digest('hex') !== sha256) throw new Error(`${archive} is not the expected file (SHA-256 differs).`);
  rmSync(join(work, name), { recursive: true, force: true });
  mkdirSync(join(work, name));
  run('tar', ['-xf', archive, '-C', join(work, name), '--strip-components', '1']);
}

function buildFfmpeg(kind) {
  const folder = join(work, kind, 'ffmpeg');
  rmSync(join(work, kind), { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  // With the source under this name, FFmpeg uses short paths, and none of this
  // computer ends up in the program.
  symlinkSync('../../ffmpeg', join(folder, 'src'));
  // Every sound decoder FFmpeg has of its own. In its list seven of them stand
  // among the pictures, and one for pictures among the sounds.
  const codecs = readFileSync(join(work, 'ffmpeg', 'libavcodec', 'allcodecs.c'), 'utf8');
  const sound = codecs.slice(codecs.indexOf('/* audio codecs */'), codecs.indexOf('/* subtitles */'));
  const decoders = [...sound.matchAll(/ff_(\w+)_decoder;/g)].map(match => match[1]).filter(name => name !== 'hdr');
  decoders.push('comfortnoise', 'dvaudio', 'eightsvx_exp', 'eightsvx_fib', 'rka', 's302m', 'speex');
  run('./src/configure', [
    '--enable-cross-compile', '--target-os=darwin', `--arch=${kind}`, `--cc=clang -arch ${kind}`, '--host-cc=clang',
    // Slower without the assembler for Intel, but nothing more has to be installed.
    '--disable-x86asm',
    '--disable-programs', '--enable-ffmpeg', '--disable-doc', '--disable-debug', '--extra-cflags=-w',
    '--disable-avdevice', '--disable-postproc', '--disable-network',
    // Only what macOS has itself: zlib and bzip2 for packed tracks and PNG, and
    // Apple's decoder for xHE-AAC, which FFmpeg cannot read before version 7.1.
    '--disable-autodetect', '--enable-zlib', '--enable-bzlib', '--enable-audiotoolbox',
    // Besides sound, the three kinds of picture a playlist can have.
    '--disable-decoders', `--enable-decoder=${[...decoders, 'aac_at', 'png', 'mjpeg', 'webp'].join(',')}`,
    // A song is one file and not a list that leads to others.
    '--disable-demuxer=concat,hls',
    '--disable-encoders', '--enable-encoder=flac,pcm_s16le,pcm_s24le,pcm_f32le,wrapped_avframe',
    '--disable-muxers', '--enable-muxer=flac,wav,pcm_f32le,pcm_s16le,null',
    '--disable-protocols', '--enable-protocol=file,pipe',
    '--disable-bsfs', '--disable-filters',
    '--enable-filter=aformat,alimiter,anull,aresample,asetpts,asplit,atrim,concat,dynaudnorm,equalizer,replaygain,volume',
  ], { cwd: folder });
  run('make', ['-j', jobs], { cwd: folder });
  run('make', ['install', `DESTDIR=${join(work, kind)}`], { cwd: folder });
}

function buildMpv(kind) {
  const folder = join(work, kind);
  writeFileSync(join(folder, 'machine.ini'), `[binaries]
c = ['clang', '-arch', '${kind}']
objc = ['clang', '-arch', '${kind}']
ar = 'ar'
strip = 'strip'
pkg-config = 'pkgconf'
[properties]
needs_exe_wrapper = true
sys_root = '${folder}'
pkg_config_libdir = '${join(folder, 'usr', 'local', 'lib', 'pkgconfig')}'
[host_machine]
system = 'darwin'
cpu_family = '${kind === 'arm64' ? 'aarch64' : kind}'
cpu = '${kind === 'arm64' ? 'aarch64' : kind}'
endian = 'little'
`);
  // libmpv remembers these words, so there is no path of this computer in them.
  run('meson', ['setup', 'mpv', '../mpv', '--cross-file', 'machine.ini', '--wrap-mode', 'nodownload', '--buildtype', 'release', '-Dc_args=-w', '-Db_lundef=true',
    '-Dlibmpv=true', '-Dcplayer=false', '-Dgpl=false', '-Dbuild-date=false',
    // Everything that is optional stays out, except the sound output of macOS and
    // zlib: without it, tracks packed that way would come out as noise.
    '-Dauto_features=disabled', '-Dgl=disabled', '-Dzlib=enabled', '-Dcoreaudio=enabled', '-Dstdatomic=enabled', '-Dvector=enabled'], { cwd: folder });
  run('meson', ['compile', '-C', 'mpv', '-j', jobs], { cwd: folder });
}

/** Puts both kinds into one file, without names only a debugger needs, signs it and looks at what came out. */
function bothKinds(name, part) {
  const target = join(result, name);
  run('lipo', ['-create', ...KINDS.map(part), '-output', target]);
  run('strip', ['-x', target]);
  run('codesign', ['--force', '--sign', '-', target]);
  const needed = run('otool', ['-L', '-arch', 'all', target]).split('\n').filter(line => line.startsWith('\t')).map(line => line.trim().split(' ')[0]);
  const foreign = needed.filter(name => !/^\/(System\/Library|usr\/lib)\//.test(name) && !name.endsWith('libmpv.2.dylib'));
  if (foreign.length) throw new Error(`${target} needs ${[...new Set(foreign)].join(', ')}.`);
  if (readFileSync(target).includes(homedir())) throw new Error(`${target} contains the path of your user folder.`);
}

/**
 * The license of mpv or FFmpeg as a whole, and what stands in those of its files
 * that come from somewhere else, for example "Redistribution in binary form must
 * reproduce the above copyright notice". Only files that were compiled count.
 */
function licenses(name) {
  const notes = new Map([[readFileSync(join(work, name, SOURCES[name].license), 'utf8').trim(), SOURCES[name].license]]);
  for (const file of new Set(KINDS.flatMap(kind => compiled(name, join(work, kind, name))))) {
    for (const [comment] of readFileSync(join(work, name, file), 'utf8').matchAll(/\/\*[^]*?\*\/|(?:^\/\/.*\n)+/gm)) {
      if (!/permission is hereby granted|permission to use, copy|redistribution and use|software license|independent jpeg group's software|provided 'as-is'|BSD License\./i.test(comment)) continue;
      const text = comment.split('\n').map(line => line.replace(/^\s*(\/?\*+\/?|\/\/|#)? ?/, '').replace(/\s*\*\/$/, '').trimEnd()).join('\n').trim();
      notes.set(text, notes.has(text) ? `${notes.get(text)}, ${file}` : file);
    }
  }
  const { license, ...about } = SOURCES[name];
  return { ...about, license: 'LGPL-2.1-or-later', texts: [...notes].map(([text, files]) => ({ name: files, text })) };
}

/** The source files behind what was built, as the two ways of building have noted them. */
function compiled(name, folder) {
  const noted = name === 'mpv' ? run('ninja', ['-C', folder, '-t', 'deps'])
    : readdirSync(folder, { recursive: true }).filter(file => file.endsWith('.d')).map(file => readFileSync(join(folder, file), 'utf8')).join('\n');
  const start = name === 'mpv' ? '../../mpv/' : 'src/';
  return noted.split(/[\s\\]+/).filter(file => file.startsWith(start)).map(file => normalize(file.slice(start.length)));
}
