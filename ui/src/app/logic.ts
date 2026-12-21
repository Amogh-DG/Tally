/** Seconds as a countdown, e.g. "24:05" or "1:29:59". */
export function formatCountdown(secs: number): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return h > 0 ? `${h}:${pad(m)}:${pad(secs % 60)}` : `${m}:${pad(secs % 60)}`;
}

/** UTC ISO time as the local value of a `datetime-local` input. */
export function isoToLocalInput(iso: string | null): string {
  if (!iso) return '';
  const d = new Date(iso);
  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

/** Value of a `datetime-local` input as UTC ISO time. */
export function localInputToIso(value: string): string | null {
  return value ? new Date(value).toISOString() : null;
}

/** The day this time is counted in, "YYYY-MM-DD". Before the start of day it is still the day before. */
export function trackingDate(time: Date, dayStart: string): string {
  const d = new Date(time);
  if (isoToLocalInput(d.toISOString()).slice(11) < dayStart.padStart(5, '0')) d.setDate(d.getDate() - 1);
  return isoToLocalInput(d.toISOString()).slice(0, 10);
}

/** Sorts by due time, tasks without one last, then oldest first. */
export function byDue(
  a: { due: string | null; created: string },
  b: { due: string | null; created: string }
): number {
  const ms = (due: string | null) => (due ? Date.parse(due) : Infinity);
  // Infinity - Infinity is NaN, which falls through to the created time.
  return ms(a.due) - ms(b.due) || a.created.localeCompare(b.created);
}

/** Where a goal stands, and how many seconds are missing, left or over. */
export function goalStatus(
  secs: number,
  goalMins: number,
  kind: 'at_least' | 'at_most'
): { state: 'to_go' | 'reached' | 'left' | 'over'; secs: number } {
  const diff = goalMins * 60 - secs;
  if (kind === 'at_least') {
    return diff > 0 ? { state: 'to_go', secs: diff } : { state: 'reached', secs: 0 };
  }
  return diff >= 0 ? { state: 'left', secs: diff } : { state: 'over', secs: -diff };
}

/** One entry per line, trimmed, blank lines dropped. */
export function toLines(text: string): string[] {
  return text.split('\n').map((line) => line.trim()).filter(Boolean);
}

export function errorText(err: unknown): string {
  return (err as Error)?.message || String(err);
}
