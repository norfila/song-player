"""Builds libmpv and the program ffmpeg for the Windows app, on Linux:

    python3 scripts/build-mpv-windows.py [work folder]

On Windows this runs in the Windows Subsystem for Linux (Ubuntu), from the folder
of the project: wsl python3 scripts/build-mpv-windows.py

Both come from the same sources and only handle sound. They have no network code,
and FFmpeg writes nothing but FLAC and WAV. mpv itself insists on libass for
subtitles and text on the screen; build-mpv-windows.patch takes that out, and out of
libplacebo the one file that needs the headers of Vulkan.
Needs Python 3.10 or newer with pip, gcc, make, patch and xz. The compiler for
Windows, the sources and a few small build tools are fetched from their makers and
checked against known checksums. Nothing is installed.

The two files come out the same every time, and only the ones named in RESULT are
accepted. They go to src-tauri/resources, with notes on what they were made from; all
license texts and the source that has to be offered together with the app go to
src-tauri/windows/runtime.
The Mac has scripts/build-mpv.mjs, Linux uses the packages of the system.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

GITHUB = 'https://github.com'
SOURCES = {
    'ffmpeg': dict(name='FFmpeg', version='9.1', license='GPL-2.0-or-later', texts=['COPYING.GPLv2', 'COPYING.LGPLv2.1'],
                   source='https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz',
                   sha256='1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433'),
    'mpv': dict(name='mpv', version='0.42.0', license='LGPL-2.1-or-later', texts=['LICENSE.LGPL', 'Copyright'],
                source=f'{GITHUB}/mpv-player/mpv/archive/refs/tags/v0.42.0.tar.gz',
                sha256='bcfebbfa2b65a6d88dc97ea18117831072373e38b5785a2afb874ed4df5070dd'),
    'libplacebo': dict(name='libplacebo', version='7.387.0', license='LGPL-2.1-or-later', texts=['LICENSE'],
                       source=f'{GITHUB}/haasn/libplacebo/archive/refs/tags/v7.387.0.tar.gz',
                       sha256='f9e62d3774a9c4cfd198ec3abaa88294aaade2e31c04d5ab02bcf4abc98b1df5'),
    'fast_float': dict(name='fast_float', version='97b54ca', license='MIT', texts=['LICENSE-MIT'],
                       source=f'{GITHUB}/fastfloat/fast_float/archive/97b54ca9e75f5303507699d27c6b4f4efe4641a1.tar.gz',
                       sha256='2b132274539286e41f37857cac22aa8441d21bd86d55de825a3342b149f66801'),
    'zlib': dict(name='zlib', version='1.4', license='Zlib', texts=['LICENSE'],
                 source=f'{GITHUB}/madler/zlib/releases/download/v1.4/zlib-1.4.tar.xz',
                 sha256='4f11c512053d7bab8d9e9b89bde3575add3e4c50a383b42ef6cb837035fc5a7c'),
}
# The compiler. Its own small libraries end up in both files.
COMPILER = dict(name='llvm-mingw (libc++, compiler-rt, mingw-w64, winpthreads)', version='20261215',
                license='Apache-2.0 WITH LLVM-exception AND MIT AND ZPL-2.1 and others',
                source=f'{GITHUB}/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64.tar.xz',
                sha256='7f4e94c4c3a22644d55d161c15c3c0cb4aae2373a83af87e460bb8c0af7058be',
                texts=['LICENSE.TXT', *(f'x86_64-w64-mingw32/share/mingw32/COPYING{part}' for part in
                                        ('', '.MinGW-w64.txt', '.MinGW-w64-runtime.txt', '.winpthreads.txt'))])
# What has to come out. The app starts no other ffmpeg.exe: a new sum also belongs into
# FFMPEG_WINDOWS_SHA256 in crates/player-infrastructure/src/audio_tools.rs.
RESULT = {
    'ffmpeg.exe': '08e9b6d38a6d530fe1c1fa96cb0e447ab5827dfae17ce252973682155cb397b2',
    'libmpv-2.dll': '24dbbc97e30e8c07d26734a57a3f6b0749edb65a1e2d0ca7c5585186b3c0f6ea',
}
TARGET = 'x86_64-w64-mingw32'

root = Path(__file__).resolve().parent.parent
scripts = root / 'scripts'


def work_folder():
    if len(sys.argv) > 1:
        return Path(sys.argv[1]).resolve()
    # The folders of Windows are very slow from inside Linux.
    if str(root).startswith('/mnt/'):
        return Path.home() / '.cache' / 'song-player' / 'mpv-windows'
    return root / 'target' / 'mpv-windows'


work = work_folder()
stage = work / 'stage'  # what the libraries hand on to each other
PREFIX = '/usr/local'  # where they believe to be; the folder before it stays out of them
shared = stage / PREFIX[1:]
tools = work / 'tools'
jobs = os.environ.get('CARGO_BUILD_JOBS') or str(os.cpu_count())
env = {**os.environ, 'PATH': f"{work / 'compiler' / 'bin'}:{tools / 'bin'}:{os.environ['PATH']}", 'PYTHONPATH': str(tools)}
# Settings of this computer that would change what comes out.
for name in ('CFLAGS', 'CXXFLAGS', 'CPPFLAGS', 'LDFLAGS', 'PKG_CONFIG_PATH'):
    env.pop(name, None)


def main():
    if sys.platform != 'linux' or os.uname().machine != 'x86_64':
        sys.exit('This runs on Linux with an x64 processor, on Windows inside WSL. See README.md.')
    (work / 'downloads').mkdir(parents=True, exist_ok=True)
    for name, about in [*SOURCES.items(), ('compiler', COMPILER)]:
        unpack(name, about)
    run('patch', '-p1', '-i', scripts / 'build-mpv-windows.patch', cwd=work)
    # libplacebo looks for it here.
    shutil.rmtree(work / 'libplacebo' / '3rdparty' / 'fast_float', ignore_errors=True)
    (work / 'libplacebo' / '3rdparty' / 'fast_float').symlink_to(work / 'fast_float')
    empty(tools)
    run(sys.executable, '-m', 'pip', 'install', '--quiet', '--disable-pip-version-check', '--only-binary', ':all:', '--require-hashes',
        '--target', tools, '-r', scripts / 'build-mpv-windows-tools.txt', cwd=work)

    empty(stage)
    for step in (build_zlib, build_ffmpeg, build_libplacebo, build_mpv):
        print(f"{step.__name__.replace('build_', '')} ...", flush=True)
        step()
    finish()


def run(*command, cwd, **options):
    """Keeps quiet unless something goes wrong."""
    done = subprocess.run([str(part) for part in command], cwd=cwd, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **options)
    if done.returncode:
        sys.exit(f"{done.stdout[-6000:]}\n{' '.join(str(part) for part in command)[:300]}\nfailed in {cwd}")
    return done.stdout


def empty(folder):
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)


def checksum(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def archive_of(name, about):
    return f"{name}-{about['version']}.tar{Path(about['source']).suffix}"


def unpack(name, about):
    archive = work / 'downloads' / archive_of(name, about)
    if not archive.exists():
        print(f"Fetching {about['source']}", flush=True)
        part = archive.with_suffix('.part')
        with urllib.request.urlopen(about['source']) as answer, open(part, 'wb') as file:
            shutil.copyfileobj(answer, file)
        part.rename(archive)
    if checksum(archive) != about['sha256']:
        sys.exit(f'{archive} is not the expected file (SHA-256 differs).')
    empty(work / name)
    run('tar', '-xf', archive, '-C', work / name, '--strip-components', '1', cwd=work)


def build_zlib():
    folder = work / 'zlib'
    parts = 'adler32 compress crc32 deflate infback inffast inflate inftrees trees uncompr zutil'.split()
    run(f'{TARGET}-clang', '-O2', '-c', *(f'{part}.c' for part in parts), cwd=folder)
    (shared / 'lib' / 'pkgconfig').mkdir(parents=True)
    (shared / 'include').mkdir()
    run(f'{TARGET}-ar', 'rcs', shared / 'lib' / 'libz.a', *(f'{part}.o' for part in parts), cwd=folder)
    for header in ('zlib.h', 'zconf.h'):
        shutil.copy(folder / header, shared / 'include')
    (shared / 'lib' / 'pkgconfig' / 'zlib.pc').write_text(
        f"libdir={PREFIX}/lib\nincludedir={PREFIX}/include\nName: zlib\nDescription: zlib\nVersion: {SOURCES['zlib']['version']}\nLibs: -L${{libdir}} -lz\nCflags: -I${{includedir}}\n")


def build_ffmpeg():
    folder = work / 'build-ffmpeg'
    empty(folder)
    # With the source under this name, FFmpeg uses short paths, and none of this
    # computer ends up in the program.
    (folder / 'src').symlink_to('../ffmpeg')
    # Every sound decoder FFmpeg has of its own. In its list seven of them stand among
    # the pictures, and one for pictures among the sounds. Besides sound, the three
    # kinds of picture a playlist can have.
    codecs = (work / 'ffmpeg' / 'libavcodec' / 'allcodecs.c').read_text()
    known = re.findall(r'ff_(\w+)_decoder;', codecs)
    sound = re.findall(r'ff_(\w+)_decoder;', codecs[codecs.index('/* audio codecs */'):codecs.index('/* subtitles */')])
    others = 'comfortnoise dvaudio eightsvx_exp eightsvx_fib rka s302m speex png mjpeg webp'.split()
    if missing := set(others) - set(known):
        sys.exit(f"FFmpeg has no decoder {', '.join(missing)} any more.")
    decoders = list(dict.fromkeys([name for name in sound if name != 'hdr'] + others))
    run('./src/configure', f'--prefix={PREFIX}', '--enable-cross-compile', '--target-os=mingw32', '--arch=x86_64', f'--cross-prefix={TARGET}-',
        f'--cc={TARGET}-clang', f'--cxx={TARGET}-clang++', '--host-cc=gcc', '--pkg-config=false',
        # Ten decoders for the sound of old games are only built in this way. The app is under the GPL too.
        '--enable-gpl',
        # A little slower without the assembler, but nothing more has to be installed.
        '--disable-x86asm',
        '--disable-programs', '--enable-ffmpeg', '--disable-doc', '--disable-debug',
        '--extra-cflags=-w -I../stage/usr/local/include', '--extra-ldflags=-static -L../stage/usr/local/lib -Wl,--no-insert-timestamp',
        '--disable-avdevice', '--disable-network',
        # Only zlib, for packed tracks and PNG.
        '--disable-autodetect', '--enable-w32threads', '--enable-zlib',
        '--disable-decoders', f"--enable-decoder={','.join(decoders)}",
        # A song is one file and not a list that leads to others.
        '--disable-demuxer=concat,hls',
        '--disable-encoders', '--enable-encoder=flac,pcm_s16le,pcm_s24le,pcm_f32le,wrapped_avframe',
        '--disable-muxers', '--enable-muxer=flac,wav,pcm_f32le,pcm_s16le,null',
        '--disable-protocols', '--enable-protocol=file,pipe',
        '--disable-bsfs', '--enable-bsf=ahx_to_mp2', '--enable-parser=mpegaudio', '--disable-filters',
        '--enable-filter=aformat,alimiter,anull,aresample,asetpts,asplit,atrim,concat,dynaudnorm,equalizer,replaygain,volume', cwd=folder)
    run('make', '-j', jobs, cwd=folder)
    run('make', 'install', f'DESTDIR={stage}', cwd=folder)


def meson(name, *options):
    folder = work / f'build-{name}'
    shutil.rmtree(folder, ignore_errors=True)
    # In here and not among the options, which libmpv remembers. Error messages name the
    # file they come from, and with that the folder of this computer.
    (work / 'machine.ini').write_text(f"""[binaries]
c = '{TARGET}-clang'
cpp = '{TARGET}-clang++'
ar = '{TARGET}-ar'
strip = '{TARGET}-strip'
windres = '{TARGET}-windres'
dlltool = '{TARGET}-dlltool'
pkg-config = 'pkgconf'
[properties]
needs_exe_wrapper = true
sys_root = '{stage}'
pkg_config_libdir = '{shared}/lib/pkgconfig'
[built-in options]
c_args = ['-w', '-ffile-prefix-map={stage}=']
cpp_args = ['-w', '-ffile-prefix-map={stage}=']
c_link_args = ['-static', '-Wl,--no-insert-timestamp']
cpp_link_args = ['-static', '-Wl,--no-insert-timestamp']
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
""")
    # Everything that is optional stays out unless it is named.
    run('meson', 'setup', folder, name, '--cross-file', 'machine.ini', '--wrap-mode', 'nodownload', '--buildtype', 'release',
        '--libdir', 'lib', '-Dauto_features=disabled', *options, cwd=work)
    run('meson', 'compile', '-C', folder, '-j', jobs, cwd=work)
    return folder


def build_libplacebo():
    folder = meson('libplacebo', f'--prefix={PREFIX}', '-Ddefault_library=static', '-Ddemos=false')
    run('meson', 'install', '-C', folder, '--destdir', stage, cwd=work)
    # It is written in C++, which who uses it in C has to be told.
    note = shared / 'lib' / 'pkgconfig' / 'libplacebo.pc'
    note.write_text(re.sub(r'^Libs: .*', r'\g<0> -lc++', note.read_text(), flags=re.M))


def build_mpv():
    meson('mpv', '--prefix=/', '-Ddefault_library=shared', '-Dprefer_static=true', '-Db_lundef=true', '-Dlibmpv=true', '-Dcplayer=false', '-Dgpl=false', '-Dbuild-date=false',
          # The sound output of Windows, and zlib: without it, tracks packed that way
          # would come out as noise.
          '-Dgl=disabled', '-Dzlib=enabled', '-Dwasapi=enabled', '-Dwin32-threads=enabled', '-Dvector=enabled')


def finish():
    """Looks at what came out and puts it where the app is built from."""
    ready = work / 'ready'
    empty(ready)
    for made in (work / 'build-ffmpeg' / 'ffmpeg.exe', work / 'build-mpv' / 'libmpv-2.dll'):
        file = ready / made.name
        run(f'{TARGET}-strip', '-o', file, made, cwd=work)
        needed = re.findall(r'DLL Name: (\S+)', run('llvm-objdump', '-p', file, cwd=work))
        if foreign := [name for name in needed if name.lower().startswith('lib')]:
            sys.exit(f"{file} needs {', '.join(foreign)}.")
        # Windows also keeps text with a zero behind every letter.
        # The compiler's own libraries name the folder they were built in by their makers, at
        # GitHub, where the user has the same name as in every other build there.
        text = file.read_bytes().replace(b'\0', b'').replace(b'/home/runner/work/llvm-mingw/', b'')
        if any(str(folder).encode() in text for folder in (Path.home(), work, root)):
            sys.exit(f'{file} contains a folder of this computer.')
    sums = {name: checksum(ready / name) for name in RESULT}
    if sums != RESULT:
        sys.exit(f'Something else came out than what was tested. In {ready} there is now:\n{json.dumps(sums, indent=4)}\n'
                 'If that is meant to be so, enter these sums as RESULT, and see what is said there.')

    # Beside each file what it was made from. These notes are in the repository too.
    ffmpeg = root / 'src-tauri' / 'resources' / 'ffmpeg'
    mpv = root / 'src-tauri' / 'resources' / 'mpv'
    shutil.copyfile(ready / 'ffmpeg.exe', ffmpeg / 'ffmpeg.exe')
    shutil.copyfile(ready / 'libmpv-2.dll', mpv / 'libmpv-2.dll')
    shutil.copyfile(work / 'ffmpeg' / 'COPYING.GPLv2', ffmpeg / 'LICENSE')
    shutil.copyfile(work / 'mpv' / 'LICENSE.GPL', mpv / 'LICENSE.GPL.txt')
    shutil.copyfile(work / 'mpv' / 'LICENSE.LGPL', mpv / 'LICENSE.LGPL.txt')
    shutil.copyfile(work / 'mpv' / 'Copyright', mpv / 'Copyright.txt')
    parts = [{key: about[key] for key in ('name', 'version', 'license', 'source', 'sha256')} for about in [*SOURCES.values(), COMPILER]]
    (mpv / 'build-manifest.json').write_text(json.dumps({
        'platform': 'windows-x86_64', 'builtBy': 'scripts/build-mpv-windows.py', 'library': 'libmpv-2.dll', 'librarySha256': sums['libmpv-2.dll'],
        'license': 'GPL-2.0-or-later as a whole, because of the FFmpeg inside', 'parts': parts}, indent=2) + '\n')
    configuration = re.search(r'#define FFMPEG_CONFIGURATION "(.*)"', (work / 'build-ffmpeg' / 'config.h').read_text())[1]
    (ffmpeg / 'BUILD.txt').write_text(f"FFmpeg {SOURCES['ffmpeg']['version']} for Windows (x64), built by scripts/build-mpv-windows.py\n"
                                      f"SHA-256 of ffmpeg.exe: {sums['ffmpeg.exe']}\n\nConfiguration:\n{configuration}\n")
    runtime = root / 'src-tauri' / 'windows' / 'runtime'
    empty(runtime)
    texts = [*(licenses(name, about) for name, about in SOURCES.items()), licenses('compiler', COMPILER)]
    (runtime / 'licenses.json').write_text(json.dumps(texts), encoding='utf-8')
    with tarfile.open(runtime / 'source.tar', 'w') as archive:
        parts = [work / 'downloads' / archive_of(name, about) for name, about in SOURCES.items()]
        for file in [*parts, *(scripts / name for name in ('build-mpv-windows.py', 'build-mpv-windows-tools.txt', 'build-mpv-windows.patch'))]:
            # Without the name of the user, which would stand beside every file.
            archive.add(file, file.name, filter=lambda entry: entry.replace(uid=0, gid=0, uname='', gname='', mode=0o644, deep=False))
    print('Ready in src-tauri/resources and src-tauri/windows/runtime')


def licenses(name, about):
    """The license of a part as a whole, and what stands in those of its files that come
    from somewhere else, for example "Redistribution in binary form must reproduce the
    above copyright notice". Only files that were compiled count."""
    notes = {(work / name / file).read_text(encoding='utf-8').replace('\r', '').strip(): Path(file).name for file in about['texts']}
    asks = re.compile(r"permission is hereby granted|permission to use, copy|redistribution and use|software license|"
                      r"independent jpeg group's software|provided 'as-is'|BSD License\.", re.I)
    for file in compiled(name):
        text = (work / name / file).read_text(encoding='utf-8', errors='replace').replace('\r', '')
        for comment in re.findall(r'/\*.*?\*/|(?:^//.*\n)+', text, re.S | re.M):
            if not asks.search(comment):
                continue
            lines = (re.sub(r'\s*\*/$', '', re.sub(r'^\s*(/?\*+/?|//|#)? ?', '', line)).rstrip() for line in comment.split('\n'))
            note = '\n'.join(lines).strip()
            notes[note] = f'{notes[note]}, {file}' if note in notes else file
    return {**{key: about[key] for key in ('name', 'version', 'source', 'sha256', 'license')},
            'texts': [{'name': files, 'text': text} for text, files in notes.items()]}


def compiled(name):
    """The source files behind what was built, as the ways of building have noted them."""
    if name == 'ffmpeg':
        folder = work / 'build-ffmpeg'
        noted = '\n'.join(file.read_text() for file in sorted(folder.rglob('*.d')))
    elif name in ('mpv', 'libplacebo'):
        folder = work / f'build-{name}'
        noted = run('ninja', '-C', folder, '-t', 'deps', cwd=work)
    else:
        return []  # one license for all of it
    files = {Path(os.path.realpath(folder / file)) for file in re.split(r'[\s\\]+', noted) if re.search(r'\.\w+$', file)}
    return sorted(str(file.relative_to(work / name)) for file in files if file.is_file() and file.is_relative_to(work / name))


main()
