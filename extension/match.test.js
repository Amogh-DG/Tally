const test = require("node:test");
const assert = require("node:assert/strict");
const { matches, isWeb } = require("./match.js");

const yes = (pattern, target) => assert.equal(matches(pattern, target), true, pattern);
const no = (pattern, target) => assert.equal(matches(pattern, target), false, pattern);

test("ignores case and surrounding spaces", () => {
  yes("  YouTube ", { url: "https://www.youtube.com/" });
  yes("youtube", { title: "Cats - YOUTUBE" });
  yes("Example.com/Feed", { url: "https://EXAMPLE.com/feed" });
  yes("firefox.EXE", { app: "Firefox.exe" });
});

test("an empty pattern never matches", () => {
  no("", { app: "firefox.exe", title: "Any", url: "https://example.com/" });
  no("   ", { app: "firefox.exe", title: "Any   thing", url: "https://example.com/" });
});

test("rule 1: the title contains the pattern, whatever its form", () => {
  yes("cat videos", { title: "Best cat videos of the year" });
  yes("x.com", { title: "How x.com changed" });
  yes("a/b", { title: "An a/b test" });
  no("dog videos", { title: "Best cat videos of the year" });
});

test("rule 2: a pattern with / matches inside the url only", () => {
  yes("youtube.com/shorts", { url: "https://www.youtube.com/shorts/abc" });
  no("youtube.com/shorts", { url: "https://www.youtube.com/watch?v=abc" });
  no("youtube.com/", { app: "youtube.com/", url: "" });
});

test("rule 3: a pattern with . matches the whole app name, the host or a subdomain", () => {
  yes("steam.exe", { app: "steam.exe" });
  no("steam.exe", { app: "notsteam.exe" });
  yes("x.com", { url: "https://x.com/home" });
  yes("x.com", { url: "https://mobile.x.com:8443/home" });
  no("x.com", { url: "https://www.netflix.com/browse", title: "Netflix" });
  no("x.com", { url: "https://x.com.example.org/" });
  no("x.com", { url: "https://example.org/x.com" });
});

test("rule 4: any other pattern matches inside the app name or the host", () => {
  yes("steam", { app: "steamwebhelper.exe" });
  yes("reddit", { url: "https://old.reddit.com/" });
  no("reddit", { url: "https://example.com/reddit" });
});

test("a missing or broken url matches nothing by host", () => {
  no("example", {});
  no("example.com", { url: "" });
  no("example", { url: "not a url example" });
});

test("only http and https pages count as web pages", () => {
  for (const url of ["http://example.com/", "https://example.com/"]) assert.equal(isWeb(url), true, url);
  for (const url of [
    "about:blank",
    "about:reader?url=https://example.com/",
    "moz-extension://id/blocked.html",
    "file:///C:/notes.txt",
    "javascript:alert(1)",
    "data:text/html,https://example.com/",
    "view-source:https://example.com/",
    undefined,
  ]) {
    assert.equal(isWeb(url), false, url);
  }
});
