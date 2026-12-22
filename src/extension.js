// The web engine sees every ViewZero tab, and this extension's own window, as separate windows.
// It also calls them pop-ups. Without this, an extension that asks for the tab in front would
// find itself or nothing.
(() => {
  const tabs = globalThis.chrome?.tabs;
  if (!tabs?.query) return;
  const ask = tabs.query.bind(tabs);
  const find = async (q) => {
    const { currentWindow, lastFocusedWindow, windowId, windowType, ...rest } = q;
    const here = currentWindow || lastFocusedWindow || windowId === -2;
    if (windowId >= 0) rest.windowId = windowId;
    if (windowType && windowType !== "normal") rest.windowType = windowType;
    if (!here && !q.active) return ask(rest);
    const own = await chrome.runtime.getContexts({ contextTypes: ["TAB"] });
    const all = (await ask(rest)).filter((t) => !own.some((c) => c.tabId === t.id));
    all.sort((a, b) => (b.lastAccessed ?? 0) - (a.lastAccessed ?? 0));
    return here && q.active ? all.slice(0, 1) : all;
  };
  tabs.query = (q, done) => {
    const found = find(q ?? {});
    if (typeof done !== "function") return found;
    found.then(done);
  };
})();
