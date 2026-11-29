// design/shot-app.mjs —— 应用页面截图（Edge headless CDP）
// 用法: node shot-app.mjs [baseUrl] [outDir]
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const HERE = dirname(fileURLToPath(import.meta.url));
const BASE = process.argv[2] || "http://127.0.0.1:8787";
const OUT = process.argv[3] || join(HERE, "app-shots");
mkdirSync(OUT, { recursive: true });

const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const PORT = 9700 + Math.floor(Math.random() * 200);
const PROFILE = join(tmpdir(), "kz-shot-" + Date.now());
const ROUTES = [
  ["/", "01-home"],
  ["/cards", "02-cards"],
  ["/decks", "03-decks"],
  ["/decks/new", "04-deck-new"],
  ["/decks/demo/edit", "05-deck-edit"],
  ["/boards", "06-boards"],
  ["/analysis", "07-analysis"],
  ["/diy", "08-diy"],
  ["/settings", "09-settings"]
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const child = spawn(EDGE, [
  "--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run",
  "--remote-debugging-port=" + PORT, "--user-data-dir=" + PROFILE,
  "--window-size=1440,900", "about:blank"
], { stdio: "ignore" });

async function wsUrl() {
  for (let i = 0; i < 100; i++) {
    try {
      const list = await (await fetch("http://127.0.0.1:" + PORT + "/json/list")).json();
      const page = list.find((t) => t.type === "page");
      if (page && page.webSocketDebuggerUrl) return page.webSocketDebuggerUrl;
    } catch (e) { /* not up yet */ }
    await sleep(250);
  }
  throw new Error("devtools not ready");
}

const ws = new WebSocket(await wsUrl());
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0;
const pending = new Map();
const problems = [];
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const p = pending.get(msg.id); pending.delete(msg.id);
    if (msg.error) p.reject(new Error(JSON.stringify(msg.error))); else p.resolve(msg.result);
    return;
  }
  if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") {
    problems.push("console.error: " + msg.params.args.map((a) => a.value ?? a.description ?? a.type).join(" "));
  }
  if (msg.method === "Runtime.exceptionThrown") {
    problems.push("exception: " + (msg.params.exceptionDetails?.exception?.description || msg.params.exceptionDetails?.text));
  }
};
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const mid = ++id; pending.set(mid, { resolve, reject });
  ws.send(JSON.stringify({ id: mid, method, params }));
});

await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });

let demoId = "";
try {
  const demo = await (await fetch(BASE + "/api/decks", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ mode: "official", mainNation: "04苏联", allyNation: "05美国" }) })).json();
  demoId = demo.id || "";
  if (demoId) {
    await fetch(BASE + "/api/decks/" + demoId, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ name: "示例卡组", cards: [
      { cardId: "war_production", count: 4 }, { cardId: "kv1_1939", count: 4 },
      { cardId: "t34_85_1945", count: 2 }, { cardId: "1st_airborne", count: 2 }
    ] }) });
    ROUTES[4] = ["/decks/" + demoId + "/edit", "05-deck-edit"];
  }
} catch (e) { console.log("demo deck skipped:", e.message); }

for (const [route, name] of ROUTES) {
  await send("Page.navigate", { url: BASE + "/#" + route });
  await sleep(1100);
  const shot = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
  writeFileSync(join(OUT, name + ".png"), Buffer.from(shot.data, "base64"));
  console.log("shot", name);
}

const metrics = await send("Runtime.evaluate", {
  returnByValue: true,
  expression: "({ sheets: document.styleSheets.length, numfields: document.querySelectorAll('num-field').length, theme: document.documentElement.dataset.theme, title: document.title })"
});
console.log("probe:", JSON.stringify(metrics.result.value));
if (problems.length) {
  console.log("PROBLEMS:\n" + problems.join("\n"));
  process.exitCode = 1;
} else {
  console.log("no console errors");
}
if (demoId) {
  try { await fetch(BASE + "/api/decks/" + demoId + "/purge", { method: "DELETE" }); } catch (e) {}
}
ws.close();
child.kill();