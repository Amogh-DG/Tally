const PORT = 5610;
const API = `http://127.0.0.1:${PORT}/api/0`;
const POLL_MS = 5000;
const PULSETIME_SECS = 15;
const SETTLE_MS = 300;
const BLOCK_PAGE = browser.runtime.getURL("blocked.html");

let policy = null; // null while Tally is not answering: record nothing, block nothing
let hostname = "";
let readyBucket = "";
let settleTimer;
const leaving = new Set(); // ids of tabs already on their way to the block page

async function call(path, body) {
  const res = await fetch(API + path, {
    cache: "no-store", // keeps private patterns out of the disk cache
    redirect: "error", // never leave 127.0.0.1
    signal: AbortSignal.timeout(4000),
    ...(body && {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),
  });
  if (!res.ok && res.status !== 304) throw new Error(`${path}: ${res.status}`);
  return res;
}

async function loadPolicy() {
  try {
    const info = await (await call("/info")).json();
    if (info.app !== "tally") throw new Error("not Tally");
    const next = await (await call("/tally/browser-policy")).json();
    if (!Array.isArray(next.private) || !Array.isArray(next.blocked)) throw new Error("bad policy");
    hostname = info.hostname;
    policy = next;
  } catch {
    policy = null;
  }
}

const matchesAny = (patterns, { url, title }) =>
  patterns.some((pattern) => matches(pattern, { app: "firefox.exe", title, url }));

const isBlocked = (tab) => policy !== null && isWeb(tab.url) && matchesAny(policy.blocked, tab);

function block({ id, url, title }) {
  // Moving a tab fires more updates that still carry the old url. Acting on those would restart
  // the move over and over.
  if (leaving.has(id)) return;
  leaving.add(id);
  // Encoded because Firefox can show the address as the window title while the page loads,
  // and Tally matches window titles.
  const page = btoa(encodeURIComponent(JSON.stringify({ url, title })));
  browser.tabs
    .update(id, { url: `${BLOCK_PAGE}#${page}`, loadReplace: true })
    .catch(() => {}); // the tab was closed meanwhile
}

async function record() {
  try {
    const win = await browser.windows.getLastFocused();
    const [tab] = await browser.tabs.query({ active: true, windowId: win.id });
    if (!policy || policy.paused || !win.focused || win.type !== "normal") return;
    // shortcut: a page that never finishes loading is not recorded, because its title may still
    // be unknown and could be private. Revisit if real sites go missing.
    if (!tab || tab.status !== "complete" || !isWeb(tab.url)) return;
    if (matchesAny(policy.private, tab) || isBlocked(tab)) return;

    const heartbeat = {
      timestamp: new Date().toISOString(),
      duration: 0,
      data: { url: tab.url, title: tab.title },
    };
    const bucket = `/buckets/${encodeURIComponent(`aw-watcher-web-firefox_${hostname}`)}`;
    if (readyBucket !== bucket) {
      await call(bucket, { client: "tally-firefox", type: "web.tab.current", hostname });
      readyBucket = bucket;
    }
    await call(`${bucket}/heartbeat?pulsetime=${PULSETIME_SECS}`, heartbeat);
  } catch {
    readyBucket = ""; // Tally went away or lost the bucket: create it again next time
  }
}

// Waits for the title to catch up with the url, so a page is judged private by its own title.
function recordSoon() {
  clearTimeout(settleTimer);
  settleTimer = setTimeout(record, SETTLE_MS);
}

async function tick() {
  try {
    await loadPolicy();
    leaving.clear(); // try again if a page refused to go
    // Unloaded tabs are left asleep. They are checked when they wake up.
    const tabs = await browser.tabs.query({ discarded: false });
    tabs.filter(isBlocked).forEach(block);
    await record();
  } finally {
    setTimeout(tick, POLL_MS);
  }
}

browser.tabs.onUpdated.addListener(
  (id, change, tab) => {
    if (change.url) leaving.delete(id);
    if (isBlocked(tab)) block(tab);
    else if (tab.active) recordSoon();
  },
  { properties: ["url", "title", "status"] },
);
browser.tabs.onActivated.addListener(recordSoon);
browser.windows.onFocusChanged.addListener(recordSoon);

// "Try again" on the block page: ask Tally now instead of waiting for the next poll.
browser.runtime.onMessage.addListener(async (page) => {
  await loadPolicy();
  return isBlocked(page);
});

tick();
