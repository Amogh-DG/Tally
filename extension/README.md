# Tally for Firefox

This extension tells Tally which site is open in Firefox, and shows a block page in place of a site that Tally is blocking. Without it, Tally only sees window titles and can only minimize the whole Firefox window.

It talks to Tally on this computer (`http://127.0.0.1:5610`) and to nothing else. When Tally is not running, it records nothing and blocks nothing. It does not run in private windows.

## Load it

1. Open `about:debugging#/runtime/this-firefox` in Firefox.
2. Click "Load Temporary Add-on...".
3. Choose `manifest.json` in this folder.

Firefox removes temporary add-ons when it restarts, so you need to load it again each time.

A permanent install needs a copy signed by Mozilla. You get one by uploading a zip of this folder's files to addons.mozilla.org. You can choose to have it signed for your own use without listing it publicly.

## Good to know

- Starting or stopping a focus session reaches Firefox within about 5 seconds. Changed settings can take about 15. "Try again" on the block page checks right away.
- When an open tab gets blocked, text you typed on that page but did not send can be lost.
- If you change Tally's port in its settings, change `PORT` at the top of `background.js` too.

## Test

`match.js` decides which pages match a pattern. It must follow the same rules as Tally itself. Run its tests from this folder with Node:

```
node --test
```
