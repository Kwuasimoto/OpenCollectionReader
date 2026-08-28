// Evaluate JavaScript inside the running app's webview over the Chrome DevTools
// Protocol, for verifying UI changes without sending OS-level input.
//
// Start the app with the debugging port exposed:
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"; npm run tauri dev
// Then:
//   node scripts/devtools.mjs "document.title"
//   node scripts/devtools.mjs "[...document.querySelectorAll('button')].find(b => b.textContent === 'Review').click()"
const port = process.env.DEVTOOLS_PORT ?? "9222";
const expression = process.argv[2];
if (!expression) {
  console.error("usage: node scripts/devtools.mjs <js-expression>");
  process.exit(2);
}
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
ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, returnByValue: true, awaitPromise: true } }));
const reply = await new Promise((resolve) => {
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id === 1) resolve(msg);
  };
});
ws.close();
if (reply.result?.exceptionDetails) {
  console.error(reply.result.exceptionDetails.exception?.description ?? reply.result.exceptionDetails.text);
  process.exit(1);
}
console.log(JSON.stringify(reply.result?.result?.value ?? null));
