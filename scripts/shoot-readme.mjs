// Regenerate the README screenshots from the running app over CDP.
//
// Start the app with the debugging port exposed (see devtools.mjs):
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"; npm run tauri dev
// Then:
//   node scripts/shoot-readme.mjs [outDir]        # defaults to docs/media
//
// Before each capture the DOM is scrubbed: the current Windows username is
// replaced in every rendered path (the output field, the Collection file
// tile, the log) so screenshots committed to a public repo do not leak it,
// and the status line is set to the watching state the app shows in use.
// The scrub is undone by React on the next render; nothing is persisted.
import { writeFileSync } from "node:fs";
import { userInfo } from "node:os";

const port = process.env.DEVTOOLS_PORT ?? "9222";
const out = process.argv[2] ?? "docs/media";
const username = userInfo().username;

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((t) => t.type === "page" && t.url.includes("localhost:1420"));
if (!page) {
  console.error("no app page found; is the app running with --remote-debugging-port?");
  process.exit(1);
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});

let id = 0;
const pending = new Map();
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  const settle = pending.get(msg.id);
  if (settle) {
    settle(msg);
    pending.delete(msg.id);
  }
};
const send = (method, params) =>
  new Promise((resolve) => {
    const i = ++id;
    pending.set(i, resolve);
    ws.send(JSON.stringify({ id: i, method, params }));
  });

const evaluate = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  const failed = r.result?.exceptionDetails;
  if (failed) throw new Error(failed.exception?.description ?? failed.text);
  return r.result?.result?.value;
};
const shot = async (name) => {
  const r = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(`${out}/${name}.png`, Buffer.from(r.result.data, "base64"));
  console.log(`wrote ${out}/${name}.png`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const clickTab = (label) =>
  evaluate(
    `([...document.querySelectorAll('button')].find(b => b.textContent.trim() === ${JSON.stringify(label)})
      ?? [...document.querySelectorAll('button')].find(b => b.textContent.trim().startsWith(${JSON.stringify(label)}))).click(), 'ok'`,
  );

const scrub = () =>
  evaluate(`(() => {
    const user = ${JSON.stringify(username)};
    const swap = (s) => s.split(user).join('player');
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (n.nodeValue && n.nodeValue.includes(user)) n.nodeValue = swap(n.nodeValue);
    }
    for (const el of document.querySelectorAll('input')) {
      if (el.value?.includes(user)) el.value = swap(el.value);
      if (el.title?.includes(user)) el.title = swap(el.title);
    }
    const status = document.querySelector('[data-tauri-drag-region] span.truncate');
    if (status) status.textContent = 'Watching Genshin Impact (1920x1080)';
    const dot = document.querySelector('[data-tauri-drag-region] span.h-\\\\[7px\\\\]');
    if (dot) dot.className = dot.className.replace(/bg-\\S+/, 'bg-go').replace(/shadow-\\S+/, '');
    return 'scrubbed';
  })()`);

/** A logged artifact, so the Scan tab shows a target-locked card. */
const ARTIFACT = `window.__injectPipelineEvent({
  type: 'artifact-logged', name: 'Witch of Flames Hat', sessionCount: 12, totalCount: 254,
  artifact: { setKey: 'CrimsonWitchOfFlames', slotKey: 'circlet', level: 20, rarity: 5,
    mainStatKey: 'critRate_', location: 'Yoimiya', lock: true,
    substats: [{key:'critDMG_',value:14.8},{key:'atk_',value:9.9},{key:'enerRech_',value:5.2},{key:'eleMas',value:23}] } }), 'fired'`;

await clickTab("Scan");
await evaluate(ARTIFACT);
await sleep(500);
await scrub();
await shot("scan");

await clickTab("Collection");
await sleep(400);
await scrub();
await shot("collection-characters");

await clickTab("Artifacts");
await sleep(400);
await scrub();
await shot("collection-artifacts");

await clickTab("Log");
await sleep(500);
await scrub();
await shot("log");

const leaked = await evaluate(`document.body.innerText.includes(${JSON.stringify(username)})`);
ws.close();
if (leaked) {
  console.error("REFUSING: the username is still visible somewhere on screen — check the shots before committing");
  process.exit(1);
}
console.log("ok — no username visible in any capture");
