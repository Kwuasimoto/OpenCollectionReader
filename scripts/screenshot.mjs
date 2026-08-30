// Screenshot the running app's webview over the Chrome DevTools Protocol,
// for checking UI work visually without sending OS-level input.
//
// Start the app with the debugging port exposed (see devtools.mjs), then:
//   node scripts/screenshot.mjs shot.png
const port = process.env.DEVTOOLS_PORT ?? "9222";
const out = process.argv[2] ?? "screenshot.png";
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
ws.send(JSON.stringify({ id: 1, method: "Page.captureScreenshot", params: { format: "png" } }));
const reply = await new Promise((resolve) => {
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id === 1) resolve(msg);
  };
});
ws.close();
if (!reply.result?.data) {
  console.error("no screenshot:", JSON.stringify(reply.error ?? reply));
  process.exit(1);
}
const { writeFileSync } = await import("node:fs");
writeFileSync(out, Buffer.from(reply.result.data, "base64"));
console.log(`wrote ${out}`);
