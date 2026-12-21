import { derived, writable } from 'svelte/store';
import {
  get_focus,
  get_focus_stats,
  start_focus,
  stop_focus,
  type FocusSession,
  type FocusStats,
  type Todo
} from './api';
import { errorText } from './logic';

// These stores start their timers with the first subscriber and clear them with the last.

let known: FocusSession | null = null;

/** The running session. Polled, because the tray can start and stop one too. */
export const focus = writable<FocusSession | null>(null, () => {
  refreshFocus();
  const timer = setInterval(refreshFocus, 2000);
  return () => clearInterval(timer);
});

async function refreshFocus() {
  try {
    const next = await get_focus();
    if (JSON.stringify(next) !== JSON.stringify(known)) focus.set((known = next));
  } catch {
    // Keep counting down from the session we know. The next poll tries again.
  }
}

/** Seconds left in the running session, 0 when there is none. */
export const secsLeft = derived(
  focus,
  ($focus, set: (secs: number) => void) => {
    const tick = () =>
      set($focus ? Math.max(0, Math.ceil((Date.parse($focus.ends_at) - Date.now()) / 1000)) : 0);
    tick();
    if (!$focus) return;
    const timer = setInterval(tick, 250);
    return () => clearInterval(timer);
  },
  0
);

/** Real focused time. Loaded again when a session starts or ends, and every 30 seconds. */
export const focusStats = writable<{ stats: FocusStats | null; error: string }>(
  { stats: null, error: '' },
  () => {
    const unsubscribe = focus.subscribe(refreshStats);
    const timer = setInterval(refreshStats, 30_000);
    return () => {
      unsubscribe();
      clearInterval(timer);
    };
  }
);

async function refreshStats() {
  try {
    focusStats.set({ stats: await get_focus_stats(), error: '' });
  } catch (err) {
    focusStats.set({ stats: null, error: errorText(err) });
  }
}

/** Length of the next session, as last used on the Focus screen. */
export const focusMinutes = writable(25);

export async function startFocus(minutes: number, task: Todo | null) {
  await start_focus(minutes, task?.id ?? null, task?.title ?? null);
  await refreshFocus();
}

export async function stopFocus() {
  await stop_focus();
  await refreshFocus();
}
