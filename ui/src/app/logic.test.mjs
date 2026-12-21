// Run with: node src/app/logic.test.mjs (Node 22.18 or newer)
import assert from 'node:assert';
import { byDue, formatCountdown, goalStatus, isoToLocalInput, localInputToIso, toLines, trackingDate } from './logic.ts';

assert.equal(formatCountdown(0), '0:00');
assert.equal(formatCountdown(1445), '24:05');
assert.equal(formatCountdown(5399), '1:29:59');

assert.equal(localInputToIso(''), null);
assert.equal(isoToLocalInput(null), '');
for (const local of ['2026-01-15T09:30', '2026-07-15T23:59', '2026-12-31T00:00']) {
  assert.equal(isoToLocalInput(localInputToIso(local)), local);
  assert.match(localInputToIso(local), /Z$/);
}

const dayOf = (local, dayStart) => trackingDate(new Date(local), dayStart);
assert.equal(dayOf('2026-12-21T00:00', '00:00'), '2026-12-21');
assert.equal(dayOf('2026-12-21T03:59', '04:00'), '2026-12-20');
assert.equal(dayOf('2026-12-21T04:00', '04:00'), '2026-12-21');
assert.equal(dayOf('2026-12-21T12:00', '4:00'), '2026-12-21');
assert.equal(dayOf('2027-01-01T01:00', '04:00'), '2026-12-31');

const task = (id, due, created) => ({ id, due, created });
assert.deepEqual(
  [
    task('no due, newer', null, '2026-01-02T00:00:00Z'),
    task('late', '2026-03-01T00:00:00Z', '2026-01-01T00:00:00Z'),
    task('no due, older', null, '2026-01-01T00:00:00Z'),
    task('soon', '2026-02-01T00:00:00Z', '2026-01-03T00:00:00Z')
  ].sort(byDue).map((t) => t.id),
  ['soon', 'late', 'no due, older', 'no due, newer']
);

assert.deepEqual(goalStatus(1800, 60, 'at_least'), { state: 'to_go', secs: 1800 });
assert.deepEqual(goalStatus(3600, 60, 'at_least'), { state: 'reached', secs: 0 });
assert.deepEqual(goalStatus(1800, 60, 'at_most'), { state: 'left', secs: 1800 });
assert.deepEqual(goalStatus(3600, 60, 'at_most'), { state: 'left', secs: 0 });
assert.deepEqual(goalStatus(4500, 60, 'at_most'), { state: 'over', secs: 900 });

assert.deepEqual(toLines(' bank \n\n  steam\r\n'), ['bank', 'steam']);

console.log('logic tests passed');
