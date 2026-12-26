// Only on Linux: the web engine does not say what its filter stopped. So failed requests are reported to ViewZero,
// which looks them up in the lists. The name is secret and new for each start, so a page cannot listen or join in.
{
  hide();
  const Note = CustomEvent, send = window.dispatchEvent, base = () => document.baseURI, then = Promise.prototype.then;
  const listen = EventTarget.prototype.addEventListener;
  const tell = (url, kind) => {
    try { call(send, window, [new Note("SECRET", { detail: JSON.stringify([new URL(url, base()).href, kind]) })]); } catch {}
  };
  wrap({ prototype: window }, "fetch", (f, self, args) => {
    const answer = call(f, self, args);
    try { const url = args[0] instanceof Request ? args[0].url : String(args[0]); call(then, answer, [null, () => tell(url, "xhr")]); } catch {}
    return answer;
  });
  const asked = new WeakMap();
  wrap(window.XMLHttpRequest, "open", (f, self, args) => {
    const out = call(f, self, args);
    try {
      if (!asked.has(self)) call(listen, self, ["error", () => tell(asked.get(self), "xhr")]);
      asked.set(self, String(args[1]));
    } catch {}
    return out;
  });
  wrap(window.Navigator, "sendBeacon", (f, self, args) => { try { tell(String(args[0]), "ping"); } catch {} return call(f, self, args); });
}
