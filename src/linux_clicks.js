// Reports each click of the person, and the frame it was made in. Runs in every frame, in a
// world of its own, so a page can neither see nor fake these reports. See linux_extra.rs.
(() => {
  const USE = "a[href],area,button,input,select,textarea,label,summary,object,embed,canvas,video,iframe,[onclick],[contenteditable],[tabindex='0'],[role=button],[role=link],[role=menuitem],[role=option],[role=tab]";
  const note = e => {
    if (!e.isTrusted) return;
    let useful = true, link = "";
    try {
      const at = e.composedPath().filter(n => n.nodeType == 1);
      if (e.type != "keydown") {
        useful = !at.length || getComputedStyle(at[0]).cursor == "pointer" || at.some(n => n.matches(USE));
      }
      // Only a link that can be seen explains where a click leads.
      const a = at.find(n => n.matches("a[href],area[href]"));
      if (a && (a.innerText.trim() || a.querySelector("img,svg,picture,video"))) link = String(a.href);
    } catch {}
    window.webkit.messageHandlers.vzclick.postMessage(JSON.stringify({
      top: window === window.top,
      empty: !location.protocol.startsWith("http"),
      frame: location.href,
      useful,
      link,
      menu: e.button == 2,
    }));
  };
  for (const t of ["pointerdown", "click", "auxclick", "keydown"]) addEventListener(t, note, true);
})();
