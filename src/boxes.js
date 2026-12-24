// Finds the names of the boxes on a page and hides the ones that hold adverts. Runs in a world of its own inside
// the page, so the page cannot call it. `vzBoxes(rules)` applies rules and answers when there are new names.
var vzBoxes = (() => {
  const known = [new Set(), new Set()], rules = new Set();
  let sheet = null, wait = 0, first = true, fresh = [[], []], waiting = new Map(), tell = null;
  const name = (k, s) => {
    if (s.length > 90 || known[k].has(s) || known[k].size > 20000) return;
    known[k].add(s);
    fresh[k].push(s);
  };
  const look = e => {
    if (e.id && typeof e.id == "string") name(1, e.id);
    for (const c of e.classList) name(0, c);
  };
  const adopt = () => {
    if (sheet && !document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  };
  const answer = () => {
    if (!tell || !(first || fresh[0].length || fresh[1].length)) return;
    first = false;
    const done = tell;
    tell = null;
    done(fresh.map(l => l.splice(0, 1000)));
  };
  const flush = () => {
    wait = 0;
    const been = new Set();
    for (const [e, deep] of waiting) {
      if (been.has(e)) continue;
      look(e);
      if (!deep) continue;
      been.add(e);
      for (const c of e.getElementsByTagName("*")) { been.add(c); look(c); }
    }
    waiting = new Map();
    adopt();
    answer();
  };
  new MutationObserver(list => {
    for (const m of list) {
      if (m.type == "attributes") { if (!waiting.has(m.target)) waiting.set(m.target, false); }
      else for (const n of m.addedNodes) if (n.nodeType == 1) waiting.set(n, true);
    }
    if (waiting.size && !wait) wait = setTimeout(flush, 40);
  }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "id"] });
  if (document.documentElement) waiting.set(document.documentElement, true);
  flush();
  return list => new Promise(done => {
    for (const r of list) if (!rules.has(r)) {
      rules.add(r);
      sheet ||= new CSSStyleSheet();
      try { sheet.insertRule(r + "{display:none!important}"); } catch {}
    }
    adopt();
    tell = done;
    answer();
  });
})();
