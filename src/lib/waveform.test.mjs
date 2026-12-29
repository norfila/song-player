import assert from 'node:assert/strict';
import test from 'node:test';
import { barCount, barsPath, seekbarLook, waveformBars, waveformPath, waveformShapes } from './waveform.ts';

const song = level => ({ peaks: level.map(() => 1), level, low: level, middle: level, high: level });
const within = shapes => shapes.flat().every(value => Number.isFinite(value) && value >= 0 && value <= 1);

test('a song that is loud all the time still shows its quieter parts', () => {
  const shapes = waveformShapes(song(Array.from({ length: 1000 }, (_, i) => (i < 500 ? 0.2 : 0.3))), 100);
  assert.ok(within(shapes));
  assert.deepEqual(shapes.map(shape => shape.length), [100, 100, 100]);
  assert.ok(shapes[0][20] < shapes[0][80] * 0.75);
});

test('the shapes lie on each other, the treble in front is the smallest', () => {
  const values = Array.from({ length: 1000 }, (_, i) => 0.3 + 0.2 * Math.sin(i / 30));
  const [all, middle, high] = waveformShapes({ ...song(values), middle: values.map((v, i) => v * (i % 90) / 90), high: [...values].reverse() }, 200);
  all.forEach((value, i) => assert.ok(value >= middle[i] && middle[i] >= high[i], `${i}`));
});

test('silence, one level, a single click, invalid and missing values have a shape', () => {
  assert.deepEqual(waveformShapes(song([0, 0, 0]), 3)[0], [0, 0, 0]);
  assert.deepEqual(waveformShapes(song([]), 3)[0], [0, 0, 0]);
  assert.ok(within(waveformShapes(song(Array(1000).fill(0.4)), 50)));
  assert.ok(waveformShapes(song(Array(1000).fill(0.4)), 50)[0].every(value => value > 0.9));
  assert.ok(within(waveformShapes(song(Array.from({ length: 1000 }, (_, i) => (i === 500 ? 1 : 0))), 50)));
  assert.ok(within(waveformShapes(song([Number.NaN, -1, 0.5, Infinity]), 9)));
});

test('the outline fills the width, stays inside the height and has no straight steps', () => {
  const path = waveformPath([0, 1, 0.5, 2, Number.NaN], 100, 20);
  assert.match(path, /^M0 9\.25Q.*Z$/);
  const numbers = path.match(/-?[\d.]+/g).map(Number);
  assert.ok(numbers.every((value, i) => value >= 0 && value <= (i % 2 ? 20 : 100)));
  assert.equal(path.match(/L/g).length, 1);
  assert.equal(waveformPath([1, 1], 0, 20), '');
});

test('bars differ in a song that is loud all the time, and an even tone stays even', () => {
  const loud = waveformBars(song(Array.from({ length: 1000 }, (_, i) => 0.3 + 0.03 * Math.sin(i / 4) + (i > 600 ? 0.05 : 0))), 100);
  assert.equal(loud.length, 100);
  assert.ok(within([loud]));
  assert.ok(Math.max(...loud.slice(10, 50)) - Math.min(...loud.slice(10, 50)) > 0.25);
  assert.ok(waveformBars(song(Array(1000).fill(0.4)), 50).every(value => value > 0.99));
  assert.deepEqual(waveformBars(song([0, 0]), 2), [0, 0]);
  assert.deepEqual(waveformBars(song([]), 2), [0, 0]);
  assert.ok(within([waveformBars(song([Number.NaN, -1, 0.5, Infinity]), 9)]));
});

test('bars stay inside the width and height, and silence is still there to click', () => {
  for (const width of [50, 51, 52, 53, 400]) {
    const count = barCount(width);
    const path = barsPath(Array(count).fill(1), width, 28);
    const starts = [...path.matchAll(/M(\d+) /g)].map(match => Number(match[1]));
    assert.equal(starts.length, count);
    assert.ok(starts[0] >= 0 && starts.at(-1) + 2 <= width, `${width}`);
  }
  assert.equal(barsPath([0], 2, 28), 'M0 14a1 1 0 0 1 2 0v0a1 1 0 0 1 -2 0Z');
  assert.equal(barsPath([1], 0, 28), '');
});

test('a library from before the smooth shape keeps its bars', () => {
  assert.equal(seekbarLook({ seekbarStyle: 'waveform' }), 'bars');
  assert.equal(seekbarLook({ seekbarStyle: 'waveform', waveformShape: 'smooth' }), 'smooth');
  assert.equal(seekbarLook({ seekbarStyle: 'line', waveformShape: 'smooth' }), 'line');
  assert.equal(seekbarLook({}), 'line');
});
