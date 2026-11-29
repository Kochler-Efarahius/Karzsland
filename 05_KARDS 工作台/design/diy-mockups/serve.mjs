// serve.mjs —— 仅用于 DIY 页面设计稿：静态服务 + /art/ 反向代理到 8787
// 不进产品、不建依赖；节点内置 http/fs 即可。
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const APP = resolve(HERE, "../../frontend");
const DIY = resolve(HERE, "../../assets/diy");
const PORT = Number(process.env.PORT || 5199);

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".gif": "image/gif",
  ".ico": "image/x-icon",
  ".otf": "font/otf",
  ".ttf": "font/ttf",
  ".woff2": "font/woff2",
};

const MAP = [
  ["/css/", join(APP, "css")],
  ["/js/", join(APP, "js")],
  ["/assets/", join(APP, "assets")],
  ["/diy-assets/", DIY],
];

function safeFile(base, rel) {
  const p = normalize(join(base, rel));
  return p.startsWith(base) ? p : null;
}

const server = createServer(async (req, res) => {
  const pathname = decodeURIComponent((req.url || "/").split("?")[0]);
  try {
    if (pathname.startsWith("/art/")) {
      const upstream = await import("node:http");
      const proxy = upstream.request(
        { host: "127.0.0.1", port: 8787, path: req.url, method: "GET" },
        (up) => {
          res.writeHead(up.statusCode || 502, {
            "Content-Type": up.headers["content-type"] || "image/jpeg",
            "Cache-Control": "no-store",
          });
          up.pipe(res);
        },
      );
      proxy.on("error", () => { res.writeHead(502); res.end("art unavailable"); });
      proxy.end();
      return;
    }

    let file = null;
    if (pathname === "/" || pathname === "") file = join(HERE, "index.html");
    else if (pathname === "/mock.css" || pathname === "/mock.js") file = join(HERE, pathname.slice(1));
    else {
      for (const [prefix, base] of MAP) {
        if (pathname.startsWith(prefix)) {
          file = safeFile(base, pathname.slice(prefix.length));
          break;
        }
      }
    }
    if (!file) { res.writeHead(404); res.end("not found"); return; }
    const data = await readFile(file);
    res.writeHead(200, {
      "Content-Type": MIME[extname(file).toLowerCase()] || "application/octet-stream",
      "Cache-Control": "no-store",
    });
    res.end(data);
  } catch (err) {
    res.writeHead(404);
    res.end("not found: " + pathname);
  }
});

server.listen(PORT, "127.0.0.1", () => {
  console.log("mockup: http://127.0.0.1:" + PORT + "/?page=menu");
});
