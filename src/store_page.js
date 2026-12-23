// The button on the pages of the Chrome Web Store does nothing outside Chrome. This gives it
// ViewZero's name and switches it on. A press only asks ViewZero, which shows its own question first.
((known) => {
  const state = (window.viewzeroStore ??= {});
  state.known = known;
  if (state.update) return state.update();
  const id = () => location.pathname.match(/^\/detail\/(?:.*\/)?([a-p]{32})(?:\/|$)/)?.[1];
  state.update = () => {
    const here = id();
    if (!here) return;
    for (const button of document.querySelectorAll("button")) {
      const text = button.textContent;
      const add = /Chrome/.test(text) && !/Enterprise/.test(text) && text.length < 60;
      if (!button.dataset.viewzero && !add) continue;
      const words = document.createTreeWalker(button, NodeFilter.SHOW_TEXT);
      while (words.nextNode()) {
        const node = words.currentNode;
        if (/Chrome/.test(node.data)) button.dataset.viewzero = node.data.replace(/(Google )?Chrome/, "ViewZero");
        else if (!node.data.includes("ViewZero")) continue;
        const label = state.known.includes(here) ? "Added to ViewZero" : button.dataset.viewzero;
        if (label && node.data !== label) node.data = label;
      }
      if (button.disabled) button.disabled = false;
    }
  };
  addEventListener("click", (e) => {
    const button = e.isTrusted && e.target.closest?.("button[data-viewzero]");
    if (!button) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (id() && !state.known.includes(id())) location.href = "viewzero-add:" + id();
  }, true);
  let waiting = false;
  new MutationObserver(() => {
    if (waiting) return;
    waiting = true;
    setTimeout(() => { waiting = false; state.update(); }, 60);
  }).observe(document, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["disabled"] });
  state.update();
})
