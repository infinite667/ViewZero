// Carries the names of the boxes to ViewZero and the rules back. boxes.js stands before this.
(async () => {
  const ask = window.webkit.messageHandlers.vzboxes;
  let rules = [];
  try {
    for (;;) {
      const names = await vzBoxes(rules);
      const send = () => ask.postMessage(JSON.stringify([location.href, ...names]));
      let answer = await send();
      // The lists are prepared once after an installation or an update.
      while (answer == "wait") { await new Promise(done => setTimeout(done, 1000)); answer = await send(); }
      if (!answer) return;
      rules = JSON.parse(answer);
    }
  } catch {}
})();
