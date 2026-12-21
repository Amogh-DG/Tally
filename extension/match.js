// Must follow the same rules as Tally's own matching in the Rust code.
function matches(pattern, { app = "", title = "", url = "" }) {
  pattern = pattern.trim().toLowerCase();
  if (!pattern) return false;
  app = app.toLowerCase();
  if (title.toLowerCase().includes(pattern)) return true;
  if (pattern.includes("/")) return url.toLowerCase().includes(pattern);
  const host = URL.canParse(url) ? new URL(url).hostname : "";
  if (pattern.includes(".")) {
    return app === pattern || host === pattern || host.endsWith(`.${pattern}`);
  }
  return app.includes(pattern) || host.includes(pattern);
}

const isWeb = (url) => /^https?:/i.test(url);

if (typeof module !== "undefined") module.exports = { matches, isWeb };
