document.querySelector("button").addEventListener("click", async () => {
  const page = JSON.parse(decodeURIComponent(atob(location.hash.slice(1))));
  if (await browser.runtime.sendMessage(page)) {
    // The time makes every click give a visible, announced answer.
    document.querySelector("[role=status]").textContent =
      `Still blocked at ${new Date().toLocaleTimeString()}.`;
  } else if (isWeb(page.url)) {
    location.replace(page.url);
  }
});
