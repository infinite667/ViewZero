// Runs apart from the page, so the page can neither see nor call any of this.
(() => {
  if (window !== top || !/^https?:$/.test(location.protocol)) return;
  // Back and forward can bring a page back that has this already.
  if (window.vzHello) return window.vzHello();
  // The browser asks for the next report and waits for the answer.
  const queue = [];
  let wake;
  const send = (k, more) => {
    queue.push({ k, o: location.origin, ...more });
    if (wake) wake(JSON.stringify(queue.splice(0)));
    wake = undefined;
  };
  window.vzNext = () => new Promise((done) => queue.length ? done(JSON.stringify(queue.splice(0))) : (wake = done));
  const shown = (e) => e.isConnected && !e.disabled && e.offsetWidth > 1 && e.offsetHeight > 1 && getComputedStyle(e).visibility !== "hidden";
  // Some sites keep their form in a closed off part of the page. The last used one counts.
  let root = document;
  const inputs = (where) => [...where.querySelectorAll("input")].filter(shown);
  const secrets = () => {
    const list = inputs(document);
    if (root !== document && root.host?.isConnected) list.push(...inputs(root));
    return list.filter((e) => e.type === "password");
  };
  const about = (e) => `${e.autocomplete} ${e.name} ${e.id} ${e.placeholder}`.toLowerCase();
  const user = (secret) => {
    const list = inputs(secret ? secret.form || secret.getRootNode() : root.host?.isConnected ? root : document)
      .filter((e) => /^(text|email|tel)$/.test(e.type) && !/search|otp|one-time|captcha|coupon/.test(about(e)));
    const before = secret ? list.filter((e) => e.compareDocumentPosition(secret) & 4) : list;
    const named = before.filter((e) => /user|e-?mail|login|account|identifier/.test(about(e)) || e.type === "email");
    return named.at(-1) || (secret ? before.at(-1) : undefined);
  };
  // Whether the form is for signing in. A field for a newsletter or a new password is not.
  const entrance = (list, name) => {
    if (list.length) return list.length === 1 && !/new-password/.test(list[0].autocomplete);
    return !!name && (/username|webauthn/.test(name.autocomplete) || /user|login|account|identifier/.test(`${name.name} ${name.id}`.toLowerCase())
      || /log-?in|sign-?in|auth|sso|session/i.test(location.host + location.pathname));
  };
  let last;
  const report = () => {
    const list = secrets();
    const name = list.length ? undefined : user();
    const f = list.length ? 2 : name ? 1 : 0;
    const s = entrance(list, name);
    if (`${f}${s}` !== last) send("form", { f, s });
    last = `${f}${s}`;
    return f;
  };
  // What was typed, at the moment it is sent.
  let watching;
  const capture = () => {
    const list = secrets().filter((e) => e.value);
    if (!list.length) {
      const u = user();
      if (u?.value) send("user", { u: u.value });
      return;
    }
    // A form for a new password has the old one first and the new one twice.
    const fresh = list.find((e) => /new-password/.test(e.autocomplete));
    const n = list.length;
    const pick = fresh || (n > 2 ? list[1] : n === 2 ? list[1] : list[0]);
    send("try", { u: user(list[0])?.value || "", p: pick.value });
    clearInterval(watching);
    let turns = 0;
    watching = setInterval(() => {
      if (!shown(pick)) send("gone");
      if (!shown(pick) || ++turns > 40) clearInterval(watching);
    }, 400);
  };
  const on = (name, work) => addEventListener(name, (e) => { if (e.isTrusted) work(e); }, true);
  on("submit", capture);
  on("keydown", (e) => { if (e.key === "Enter" && e.composedPath()[0]?.tagName === "INPUT") capture(); });
  on("click", (e) => {
    const button = e.composedPath().find((n) => n.matches?.("button,[type=submit],[role=button],a"));
    if (button && !(button.type === "button" && /show|hide|reveal|eye/i.test(button.className + button.ariaLabel))) capture();
    setTimeout(report, 700);
  });
  on("focusin", (e) => {
    const at = e.composedPath()[0];
    if (at?.tagName === "INPUT") root = at.getRootNode();
    report();
  });
  const set = (e, value) => {
    e.focus();
    e.value = value;
    e.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: "insertReplacementText" }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  };
  window.vzFill = (origin, name, pass) => {
    if (location.origin !== origin) return false;
    const secret = secrets()[0];
    const u = user(secret);
    if (u && name) set(u, name);
    if (secret) set(secret, pass);
    return !!(secret || u);
  };
  window.vzNew = (origin, pass) => {
    if (location.origin !== origin) return false;
    const list = secrets();
    const fresh = list.filter((e) => /new-password/.test(e.autocomplete));
    const to = fresh.length ? fresh : list.length > 2 ? list.slice(1) : list;
    to.forEach((e) => set(e, pass));
    return !!to.length;
  };
  window.vzHello = () => {
    send("page");
    last = undefined;
    report();
  };
  send("page");
  const begin = () => {
    report();
    setTimeout(report, 600);
    setTimeout(() => send("settled", { f: report() }), 1500);
    setTimeout(report, 4000);
  };
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", begin);
  else begin();
})();
