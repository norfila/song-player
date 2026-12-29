import assert from 'node:assert/strict';
import test from 'node:test';
import { dropIndex, edgeScroll, rowBefore, rowShift } from './queue-drag.ts';

test('a row lands where the gap is, for every way', () => {
  const ids = ['a', 'b', 'c', 'd', 'e'];
  for (let from = 0; from < 5; from++) for (let to = 0; to < 5; to++) {
    // What the rows look like while dragging: each at its own place plus its step.
    const seen = Array(5);
    ids.forEach((id, index) => { seen[index === from ? to : index + rowShift(index, from, to)] = id; });
    // What the move makes of it.
    const rest = ids.filter((_, index) => index !== from);
    const before = rowBefore(ids, from, to);
    rest.splice(before === null ? rest.length : rest.indexOf(before), 0, ids[from]);
    assert.deepEqual(seen, rest, `${from} to ${to}`);
  }
});

test('the place follows the pointer and stays in the list', () => {
  assert.equal(dropIndex(2, 20, 56, 5), 2);
  assert.equal(dropIndex(2, 30, 56, 5), 3);
  assert.equal(dropIndex(2, -60, 56, 5), 1);
  assert.equal(dropIndex(2, 9000, 56, 5), 4);
  assert.equal(dropIndex(2, -9000, 56, 5), 0);
  assert.equal(dropIndex(2, 30, 0, 5), 2);
});

test('the list scrolls only near its edges, faster further out', () => {
  assert.equal(edgeScroll(300, 100, 500), 0);
  assert.ok(edgeScroll(130, 100, 500) < 0 && edgeScroll(130, 100, 500) > edgeScroll(100, 100, 500));
  assert.ok(edgeScroll(480, 100, 500) > 0);
  assert.equal(edgeScroll(900, 100, 500), 14);
});
