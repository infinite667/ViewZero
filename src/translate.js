// Runs the translation engine in a page of its own, which nobody sees and which has no network.
const models = new Map();
let engine, service;
const bytes = async path => {
  const r = await fetch(path);
  if (!r.ok) throw new Error(path);
  return r.arrayBuffer();
};
const boot = () => (engine ??= bytes("/engine").then(wasmBinary => new Promise((done, fail) => {
  const b = loadBergamot({
    INITIAL_MEMORY: 41943040,
    print() {},
    printErr() {},
    onAbort: () => fail(new Error("engine")),
    onRuntimeInitialized: async () => { await 0; service = new b.BlockingService({ cacheSize: 0 }); done(b); },
    wasmBinary,
  });
})));
const ALIGN = { model: 256, lex: 64, vocab: 64, srcvocab: 64, trgvocab: 64 };
async function load(pair, parts, shift) {
  const b = await boot();
  if (models.has(pair)) return true;
  const [from, to] = pair.split("_");
  const at = {};
  for (const name of parts) {
    const data = new Uint8Array(await bytes(`/${pair}/${name}`));
    at[name] = new b.AlignedMemory(data.length, ALIGN[name]);
    at[name].getByteArrayView().set(data);
  }
  const vocabs = new b.AlignedMemoryList();
  for (const v of at.vocab ? [at.vocab] : [at.srcvocab, at.trgvocab]) vocabs.push_back(v);
  const config = { "beam-size": 1, normalize: "1.0", "word-penalty": 0, "max-length-break": 128, "mini-batch-words": 1024, workspace: 128,
    "max-length-factor": "2.0", "skip-cost": true, "cpu-threads": 0, quiet: true, "quiet-translation": true,
    "gemm-precision": shift ? "int8shiftAll" : "int8shiftAlphaAll", alignment: "soft" };
  const text = Object.entries(config).map(([k, v]) => `            ${k}: ${v}\n`).join("");
  // Two directions at most, which is what one translation through English needs.
  if (models.size > 1) {
    const [old] = models.keys();
    models.get(old).delete();
    models.delete(old);
  }
  models.set(pair, new b.TranslationModel(from, to, `\n${text}            `, at.model, at.lex ?? null, vocabs, null));
  return true;
}
// Null means that a language has to be loaded first.
async function run(pairs, texts) {
  const list = pairs.map(p => models.get(p));
  if (!service || list.includes(undefined)) return null;
  const b = await engine;
  const messages = new b.VectorString(), options = new b.VectorResponseOptions();
  const wide = /^(zh|ja|ko)/.test(pairs[0]);
  const around = texts.map(t => {
    const [, before, middle, after] = /^(\s*)([^]*?)(\s*)$/.exec(t);
    let s = middle.replaceAll("\u00ad", "");
    if (wide) s = s.replace(/([。！？])“/g, "$1 “");
    messages.push_back(s || ".");
    options.push_back({ qualityScores: false, alignment: true, html: true });
    return [before, after];
  });
  let out;
  try {
    out = list.length > 1 ? service.translateViaPivoting(list[0], list[1], messages, options) : service.translate(list[0], messages, options);
    return around.map(([before, after], i) => {
      const r = out.get(i);
      const text = r.getTranslatedText();
      r.delete?.();
      return before + text + after;
    });
  } finally {
    messages.delete();
    options.delete();
    out?.delete();
  }
}
