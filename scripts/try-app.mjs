// Starts the finished app with a song and checks that it plays it to the end:
//   node scripts/try-app.mjs <program>
// It needs nobody to watch or listen: the sound goes nowhere, and the app gets an
// empty data folder of its own. On Linux it also checks that the desktop is told
// which song is playing, and that the app quits properly while it plays.
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { setTimeout as wait } from 'node:timers/promises';

const SECONDS = 6;
/** The app counts what was really played, a little less than the song is long. */
const ENOUGH = SECONDS - 0.5;
const folder = mkdtempSync(join(tmpdir(), 'song-player-try-'));
const data = join(folder, 'data');
const title = 'A silent song';
/** What the desktop calls a program that plays music. */
const PLAYER = 'org.mpris.MediaPlayer2';

const sound = Buffer.alloc(44 + SECONDS * 88_200);
sound.write('RIFF', 0);
sound.writeUInt32LE(sound.length - 8, 4);
sound.write('WAVEfmt ', 8);
sound.writeUInt32LE(16, 16);
sound.writeUInt16LE(1, 20); // PCM
sound.writeUInt16LE(1, 22); // one channel
sound.writeUInt32LE(44_100, 24);
sound.writeUInt32LE(88_200, 28);
sound.writeUInt16LE(2, 32);
sound.writeUInt16LE(16, 34);
sound.write('data', 36);
sound.writeUInt32LE(sound.length - 44, 40);
writeFileSync(join(folder, `${title}.wav`), sound);

mkdirSync(data);
const database = new DatabaseSync(join(data, 'song-player.sqlite'));
database.exec('CREATE TABLE app_state (id INTEGER PRIMARY KEY CHECK (id = 1), json TEXT NOT NULL, updated_at INTEGER NOT NULL); PRAGMA user_version = 1;');
database.prepare('INSERT INTO app_state VALUES (1, ?, 0)').run(JSON.stringify({ settings: { outputDevice: 'null' } }));

const app = spawn(process.argv[2], [join(folder, `${title}.wav`)], { env: { ...process.env, SONG_PLAYER_DATA_DIR: data }, stdio: 'inherit' });
let ended = null;
app.on('error', error => { ended = error.message; });
app.on('exit', (code, signal) => { ended ??= `it ended by itself with ${signal ?? code}`; });

let heard = 0;
let desktop = process.platform !== 'linux';
for (let second = 0; second < 60 && ended === null && !(heard >= ENOUGH && desktop); second++) {
  await wait(1000);
  desktop ||= askAsTheDesktop('org.freedesktop.DBus.Properties.Get', `${PLAYER}.Player`, 'Metadata').includes(title);
  try {
    heard = database.prepare('SELECT max(listened_seconds) AS seconds FROM listening_history').get().seconds ?? 0;
  } catch { /* The app has not made this table yet, or is writing. */ }
}
let problem = ended ?? (heard < ENOUGH ? `it played ${heard} of ${SECONDS} seconds` : desktop ? null : 'the desktop was not told about the song');
if (!problem && process.platform === 'linux') {
  // Closing the window quits the app there, often in the middle of a song.
  await wait(1000); // The song may not be quite over yet.
  askAsTheDesktop(`${PLAYER}.Player.Play`);
  await wait(1500);
  askAsTheDesktop(`${PLAYER}.Quit`);
  for (let tries = 0; tries < 50 && ended === null; tries++) await wait(200);
  if (ended === null) problem = 'it did not quit when it was asked to';
  else if (ended !== 'it ended by itself with 0') problem = `when it was asked to quit, ${ended}`;
}
app.kill();
database.close();
await wait(1000);
rmSync(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
if (problem) {
  console.error(`The app does not work: ${problem}.`);
  process.exit(1);
}
console.log(`The app played ${heard.toFixed(2)} of ${SECONDS} seconds.`);
process.exit();

function askAsTheDesktop(method, ...values) {
  try {
    return execFileSync('gdbus', ['call', '--session', '--dest', `${PLAYER}.songplayer`, '--object-path', '/org/mpris/MediaPlayer2',
      '--method', method, ...values], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  } catch {
    return '';
  }
}
