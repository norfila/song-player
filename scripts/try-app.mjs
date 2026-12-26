// Starts the finished app with a song and checks that it plays it to the end:
//   node scripts/try-app.mjs <program>
// It needs nobody to watch or listen: the sound goes nowhere, and the app gets an
// empty data folder of its own. On Linux it also checks that the desktop is told
// which song is playing.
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
app.on('exit', code => { ended ??= `it ended by itself with ${code}`; });

let heard = 0;
let desktop = process.platform !== 'linux';
for (let second = 0; second < 60 && ended === null && !(heard >= ENOUGH && desktop); second++) {
  await wait(1000);
  desktop ||= shownByTheDesktop().includes(title);
  try {
    heard = database.prepare('SELECT max(listened_seconds) AS seconds FROM listening_history').get().seconds ?? 0;
  } catch { /* The app has not made this table yet, or is writing. */ }
}
const problem = ended ?? (heard < ENOUGH ? `it played ${heard} of ${SECONDS} seconds` : desktop ? null : 'the desktop was not told about the song');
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

function shownByTheDesktop() {
  try {
    return execFileSync('gdbus', ['call', '--session', '--dest', 'org.mpris.MediaPlayer2.songplayer', '--object-path', '/org/mpris/MediaPlayer2',
      '--method', 'org.freedesktop.DBus.Properties.Get', 'org.mpris.MediaPlayer2.Player', 'Metadata'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  } catch {
    return '';
  }
}
