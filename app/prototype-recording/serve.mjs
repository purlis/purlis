// PROTOTYPE for #10723. A file server on this machine alone, with the app's own content policy.
import { createServer } from "node:http";
import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const csp = JSON.parse(readFileSync(join(here, "../src-tauri/tauri.conf.json"), "utf8")).app
  .security.csp;
const types = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".json": "application/json",
};
const dist = join(here, process.argv[2] ?? "dist");
const port = Number(process.argv[3] ?? 5199);

const read = (req, then) => {
  const parts = [];
  req.on("data", (one) => parts.push(one));
  req.on("end", () => then(Buffer.concat(parts)));
};

createServer((req, res) => {
  const url = new URL(req.url, "http://127.0.0.1");
  if (req.method === "POST" && url.pathname === "/save") {
    read(req, (body) => {
      const name = url.searchParams.get("name").replace(/[^-\w]/g, "_");
      writeFileSync(join(here, "out", `${name}.json`), body);
      console.log(`saved ${name} ${body.length} bytes, gzip ${gzipSync(body).length}`);
      res.end("ok");
    });
    return;
  }
  // The stand-in PostHog of question 3: answers yes and writes down what it was asked.
  if (url.pathname.startsWith("/fake")) {
    read(req, (body) => {
      const said = {
        at: Date.now(),
        method: req.method,
        path: url.pathname,
        query: url.search,
        type: req.headers["content-type"],
        bytes: body.length,
        body: body.toString("base64").slice(0, 400000),
      };
      appendFileSync(join(here, "out", "posthog-requests.jsonl"), JSON.stringify(said) + "\n");
      const answer = url.pathname.endsWith("/config")
        ? {
            hasFeatureFlags: true,
            supportedCompression: ["gzip-js"],
            sessionRecording: { endpoint: "/s/", version: "v2" },
            surveys: false,
          }
        : { status: 1, featureFlags: {}, flags: {} };
      res.writeHead(200, { "content-type": "application/json" });
      res.end(JSON.stringify(answer));
    });
    return;
  }
  const root = url.pathname.startsWith("/out/") ? here : dist;
  const file = normalize(join(root, url.pathname === "/" ? "app.html" : url.pathname));
  if (!file.startsWith(root) || !existsSync(file)) {
    console.log("404", url.pathname);
    res.writeHead(404);
    return res.end();
  }
  res.writeHead(200, {
    "content-type": types[extname(file)] ?? "application/octet-stream",
    "content-security-policy": csp,
    "cache-control": "no-store",
  });
  res.end(readFileSync(file));
}).listen(port, "127.0.0.1", () => console.log("serving", dist, port, csp));
