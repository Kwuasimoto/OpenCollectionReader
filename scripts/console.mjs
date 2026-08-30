// Capture console messages and uncaught exceptions from the running app's
// webview over CDP, optionally reloading first to catch load-time errors.
//
//   node scripts/console.mjs            # listen 4s
//   node scripts/console.mjs --reload   # reload, then listen 4s
const port = process.env.DEVTOOLS_PORT ?? "9222";
const reload = process.argv.includes("--reload");
const listenMs = 4000;
const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((t) => t.type === "page" && t.url.includes("localhost:1420"));
if (!page) {
  console.error("no app page found; targets:", targets.map((t) => `${t.type} ${t.url}`));
  process.exit(1);
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});
let id = 0;
const send = (method, params = {}) => ws.send(JSON.stringify({ id: ++id, method, params }));
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.method === "Runtime.consoleAPICalled") {
    const args = msg.params.args.map((a) => a.value ?? a.description ?? a.type).join(" ");
    console.log(`[console.${msg.params.type}] ${args}`);
  }
  if (msg.method === "Runtime.exceptionThrown") {
    const d = msg.params.exceptionDetails;
    console.log(`[exception] ${d.exception?.description ?? d.text}`);
  }
  if (msg.method === "Log.entryAdded") {
    console.log(`[${msg.params.entry.source}.${msg.params.entry.level}] ${msg.params.entry.text}`);
  }
};
send("Runtime.enable");
send("Log.enable");
if (reload) send("Page.reload", { ignoreCache: true });
await new Promise((r) => setTimeout(r, listenMs));
ws.close();
console.log("(done)");
