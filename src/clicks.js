// Notes what the person clicks on in the page itself. A click inside a frame from another site never arrives here,
// so a page that opens a tab without a click of its own has borrowed one, for example from a video player.
// Runs in a world of its own inside the page. `vzClicks()` answers at the next click: true for something that
// can be clicked, false for nothing in particular.
var vzClicks = (() => {
  const USE = "a[href],area,button,input,select,textarea,label,summary,object,embed,canvas,video,iframe,[onclick],[contenteditable],[tabindex='0'],[role=button],[role=link],[role=menuitem],[role=option],[role=tab]";
  let last = null, tell = null;
  const useful = e => {
    if (e.type == "keydown") return true;
    const at = e.composedPath().filter(n => n.nodeType == 1);
    return !at.length || getComputedStyle(at[0]).cursor == "pointer" || at.some(n => n.matches(USE));
  };
  const note = e => {
    if (!e.isTrusted) return;
    try { last = useful(e); } catch { last = true; }
    answer();
  };
  const answer = () => {
    if (!tell || last === null) return;
    const done = tell, was = last;
    tell = last = null;
    done(was);
  };
  for (const t of ["pointerdown", "click", "auxclick", "keydown"]) addEventListener(t, note, true);
  return () => new Promise(done => { tell = done; answer(); });
})();
