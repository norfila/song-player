import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const args = process.argv.slice(2);
const localWindowsTools = process.platform === 'win32' && existsSync(new URL('../.tools/cargo/bin/cargo.exe', import.meta.url));
const command = localWindowsTools ? 'powershell.exe' : process.execPath;
const commandArgs = localWindowsTools
  ? ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', fileURLToPath(new URL('./desktop.ps1', import.meta.url)), ...args]
  : [fileURLToPath(new URL('../node_modules/@tauri-apps/cli/tauri.js', import.meta.url)), ...args];

// The compiler writes source paths into the program for error messages. In a
// build that is handed out, write short neutral names instead of this
// computer's folders. The last matching prefix wins, so the broadest comes first.
const env = { ...process.env };
if (args[0] === 'build') {
  const trim = path => path.replace(/[\\/]+$/, '');
  const cargoHome = localWindowsTools ? join(root, '.tools', 'cargo') : (env.CARGO_HOME || join(homedir(), '.cargo'));
  const remap = [[homedir(), 'home'], [root, 'song-player'], [cargoHome, 'cargo']]
    .map(([from, to]) => `--remap-path-prefix=${trim(from)}=${to}`);
  const existing = env.CARGO_ENCODED_RUSTFLAGS?.split('\x1f') ?? env.RUSTFLAGS?.split(' ') ?? [];
  env.CARGO_ENCODED_RUSTFLAGS = [...existing.filter(Boolean), ...remap].join('\x1f');
}
const child = spawn(command, commandArgs, { cwd: root, env, stdio: 'inherit', shell: false });
child.on('error', error => { console.error(error.message); process.exitCode = 1; });
child.on('exit', code => { process.exitCode = code ?? 1; });

