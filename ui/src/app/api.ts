import { invoke } from '@tauri-apps/api/core';

import mockDayReport from '../../../docs/fixtures/day_report.json';
import mockRangeHours from '../../../docs/fixtures/range_hours.json';
import mockSiteList from '../../../docs/fixtures/site_list.json';
import mockSearchHits from '../../../docs/fixtures/search_hits.json';
import mockSettings from '../../../docs/fixtures/settings.json';

export interface TimelineBlock {
  start: string;
  end: string;
  kind: 'app' | 'site';
  label: string;
  app: string;
}

export interface TopApp {
  app: string;
  secs: number;
}

export interface TopSite {
  domain: string;
  secs: number;
}

export interface DayReport {
  date: string;
  active_secs: number;
  timeline: TimelineBlock[];
  top_apps: TopApp[];
  top_sites: TopSite[];
}

export interface RangeHoursItem {
  date: string;
  active_secs: number;
}

export type RangeHours = RangeHoursItem[];

export interface PageItem {
  url: string;
  title: string;
  secs: number;
}

export interface SiteItem {
  domain: string;
  secs: number;
  pages: PageItem[];
}

export type SiteList = SiteItem[];

export interface Hit {
  kind: 'site' | 'page';
  domain: string;
  url?: string | null;
  title?: string | null;
  score: number;
  secs: number;
}

export interface BlockRule {
  pattern: string;
  /** null: only blocked during focus sessions. 0: always blocked. */
  daily_limit_mins: number | null;
}

export interface Category {
  name: string;
  patterns: string[];
  goal_mins: number | null;
  goal_kind: 'at_least' | 'at_most';
}

export interface Settings {
  version: number;
  afk_timeout_secs: number;
  day_start: string;
  port: number;
  extension_origins: string[];
  data_dir: string;
  private_patterns: string[];
  block_rules: BlockRule[];
  categories: Category[];
  break_reminder_mins: number;
  recap_time: string;
}

export interface Todo {
  id: string;
  title: string;
  due: string | null;
  done_at: string | null;
  created: string;
}

export interface FocusSession {
  started_at: string;
  ends_at: string;
  task_id: string | null;
  task_title: string | null;
}

export interface FocusStats {
  today_secs: number;
  by_task: Record<string, number>;
}

export interface CategoryTime {
  name: string;
  secs: number;
}

export interface ServerStatus {
  reachable: boolean;
}

const isMock = (): boolean => {
  return (
    import.meta.env.VITE_MOCK === '1' ||
    import.meta.env.VITE_MOCK === 'true' ||
    typeof window === 'undefined' ||
    !(window as any).__TAURI_INTERNALS__
  );
};

// Mock state lives in memory, so edits last until the page reloads.
const minutesFromNow = (mins: number): string => new Date(Date.now() + mins * 60_000).toISOString();

let mockSettingsState = {
  version: 1,
  private_patterns: [],
  block_rules: [
    { pattern: 'youtube.com', daily_limit_mins: 30 },
    { pattern: 'reddit.com', daily_limit_mins: null }
  ],
  categories: [
    { name: 'Work', patterns: ['code.exe', 'github.com', 'docs.rs'], goal_mins: 240, goal_kind: 'at_least' },
    { name: 'Social', patterns: ['reddit.com', 'discord'], goal_mins: 30, goal_kind: 'at_most' },
    { name: 'Video', patterns: ['youtube.com', 'netflix.com'], goal_mins: 60, goal_kind: 'at_most' },
    { name: 'Games', patterns: ['steam'], goal_mins: null, goal_kind: 'at_most' }
  ],
  break_reminder_mins: 90,
  recap_time: '21:00',
  ...(mockSettings as Partial<Settings>)
} as Settings;

let mockTodos: Todo[] = [
  { id: 'mock-1', title: 'Write the project report', due: minutesFromNow(-180), done_at: null, created: minutesFromNow(-3000) },
  { id: 'mock-2', title: 'Review pull requests', due: minutesFromNow(1500), done_at: null, created: minutesFromNow(-2000) },
  { id: 'mock-3', title: 'Read the serde docs', due: null, done_at: null, created: minutesFromNow(-1000) },
  { id: 'mock-4', title: 'Fix the date picker colors', due: null, done_at: minutesFromNow(-600), created: minutesFromNow(-4000) }
];

/** Every mock session, newest last. Only the last one can still be running. */
const mockSessions: FocusSession[] = [
  { started_at: minutesFromNow(-300), ends_at: minutesFromNow(-255), task_id: 'mock-1', task_title: null }
];

export async function get_day(date: string): Promise<DayReport> {
  if (isMock()) {
    return { ...mockDayReport, date } as DayReport;
  }
  return await invoke<DayReport>('get_day', { date });
}

export async function get_range_hours(from: string, to: string): Promise<RangeHours> {
  if (isMock()) {
    return mockRangeHours as RangeHours;
  }
  return await invoke<RangeHours>('get_range_hours', { from, to });
}

export async function get_sites(from: string, to: string): Promise<SiteList> {
  if (isMock()) {
    return mockSiteList as SiteList;
  }
  return await invoke<SiteList>('get_sites', { from, to });
}

export async function search(
  query: string,
  mode: string,
  site?: string | null,
  from?: string | null,
  to?: string | null
): Promise<Hit[]> {
  if (isMock()) {
    return mockSearchHits as Hit[];
  }
  return await invoke<Hit[]>('search', { query, mode, site, from, to });
}

export async function export_json(from: string, to: string, path: string): Promise<string> {
  if (isMock()) {
    return path;
  }
  return await invoke<string>('export_json', { from, to, path });
}

export async function get_settings(): Promise<Settings> {
  if (isMock()) {
    return structuredClone(mockSettingsState);
  }
  return await invoke<Settings>('get_settings');
}

export async function set_settings(settings: Settings): Promise<Settings> {
  if (isMock()) {
    mockSettingsState = structuredClone(settings);
    return settings;
  }
  return await invoke<Settings>('set_settings', { settings });
}

/** Saves only the given fields. Several views edit settings, so the rest is read again right before. */
export async function update_settings(patch: Partial<Settings>): Promise<Settings> {
  return await set_settings({ ...(await get_settings()), ...patch });
}

export async function get_todos(): Promise<Todo[]> {
  if (isMock()) {
    return structuredClone(mockTodos);
  }
  return await invoke<Todo[]>('get_todos');
}

export async function save_todos(todos: Todo[]): Promise<Todo[]> {
  if (isMock()) {
    mockTodos = structuredClone(todos);
    return todos;
  }
  return await invoke<Todo[]>('save_todos', { todos });
}

export async function get_focus(): Promise<FocusSession | null> {
  if (isMock()) {
    const last = mockSessions[mockSessions.length - 1];
    return Date.parse(last.ends_at) > Date.now() ? { ...last } : null;
  }
  return await invoke<FocusSession | null>('get_focus');
}

export async function start_focus(
  minutes: number,
  taskId: string | null,
  taskTitle: string | null
): Promise<FocusSession> {
  if (isMock()) {
    await stop_focus();
    const session = {
      started_at: minutesFromNow(0),
      ends_at: minutesFromNow(minutes),
      task_id: taskId,
      task_title: taskTitle
    };
    mockSessions.push(session);
    return { ...session };
  }
  return await invoke<FocusSession>('start_focus', { minutes, taskId, taskTitle });
}

export async function stop_focus(): Promise<void> {
  if (isMock()) {
    const last = mockSessions[mockSessions.length - 1];
    if (Date.parse(last.ends_at) > Date.now()) last.ends_at = minutesFromNow(0);
    return;
  }
  await invoke('stop_focus');
}

export async function get_focus_stats(): Promise<FocusStats> {
  if (isMock()) {
    const stats: FocusStats = { today_secs: 0, by_task: {} };
    for (const s of mockSessions) {
      const secs = (Math.min(Date.now(), Date.parse(s.ends_at)) - Date.parse(s.started_at)) / 1000;
      stats.today_secs += secs;
      if (s.task_id) stats.by_task[s.task_id] = (stats.by_task[s.task_id] ?? 0) + secs;
    }
    return stats;
  }
  return await invoke<FocusStats>('get_focus_stats');
}

export async function get_category_times(from: string, to: string): Promise<CategoryTime[]> {
  if (isMock()) {
    const first = Date.parse(from) / 86_400_000;
    const last = Date.parse(to) / 86_400_000;
    return [...mockSettingsState.categories.map((c) => c.name), 'Other'].map((name, i) => {
      let secs = 0;
      for (let day = first; day <= last; day++) secs += ((day * 7 + i * 5) % 9) * 900;
      return { name, secs };
    });
  }
  return await invoke<CategoryTime[]>('get_category_times', { from, to });
}

export async function server_status(): Promise<ServerStatus> {
  if (isMock()) {
    return { reachable: true };
  }
  return await invoke<ServerStatus>('server_status');
}

// CamelCase convenience aliases
export const getDay = get_day;
export const getRangeHours = get_range_hours;
export const getSites = get_sites;
export const exportJson = export_json;
export const getSettings = get_settings;
export const setSettings = set_settings;
export const serverStatus = server_status;
