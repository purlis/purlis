// PROTOTYPE for #10723. Question 3: everything posthog-js asks for by itself. Every way out of
// the page is replaced before it loads, so nothing leaves: the list of asks is the answer.
import { appendFileSync, rmSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { it } from "vitest";

const OUT = `${process.cwd()}/prototype-recording/out/posthog-asks.jsonl`;
const HOST = "https://stand-in.invalid";
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const arm = process.env.ARM || "defaults";

const note = (what: Record<string, unknown>) =>
  appendFileSync(OUT.replace(".jsonl", `-${arm}.jsonl`), `${JSON.stringify(what)}\n`);

async function text(body: unknown): Promise<string> {
  if (body === undefined || body === null) return "";
  if (typeof body === "string") return body;
  const bytes = Buffer.from(await new Response(body as BodyInit).arrayBuffer());
  try {
    return gunzipSync(bytes).toString("utf8");
  } catch {
    return bytes.toString("utf8");
  }
}

const answer = (url: string) => {
  if (/\/config($|\?)/.test(url))
    return {
      hasFeatureFlags: true,
      supportedCompression: ["gzip-js"],
      // What the server may say: which script records, and that a canvas is recorded.
      sessionRecording: {
        endpoint: "/s/",
        version: "v2",
        recordCanvas: true,
        canvasFps: 3,
        canvasQuality: "0.4",
        scriptConfig: { script: "named-by-the-server" },
        networkPayloadCapture: { recordBody: true, recordHeaders: true },
      },
      surveys: true,
      autocaptureExceptions: true,
      capturePerformance: { network_timing: true, web_vitals: true },
      heatmaps: true,
    };
  return { status: 1, featureFlags: {}, flags: {} };
};

it(`posthog-js, ${arm}`, async () => {
  rmSync(OUT.replace(".jsonl", `-${arm}.jsonl`), { force: true });
  const from = Date.now();
  window.fetch = globalThis.fetch = (async (input: any, init: any = {}) => {
    const url = String(input?.url ?? input);
    const said = await text(init.body);
    note({ by: "fetch", at: Date.now() - from, method: init.method ?? "GET", url, said });
    return new Response(JSON.stringify(answer(url)), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  }) as never;
  navigator.sendBeacon = ((url: string, body: unknown) => {
    void text(body).then((said) => note({ by: "beacon", at: Date.now() - from, url, said }));
    return true;
  }) as never;
  window.XMLHttpRequest = class {
    method = "";
    url = "";
    readyState = 0;
    status = 0;
    responseText = "";
    onreadystatechange: (() => void) | null = null;
    open(method: string, url: string) {
      this.method = method;
      this.url = url;
    }
    setRequestHeader() {}
    addEventListener() {}
    send(body: unknown) {
      const at = Date.now() - from;
      void text(body).then((said) => {
        note({ by: "xhr", at, method: this.method, url: this.url, said });
        this.readyState = 4;
        this.status = 200;
        this.responseText = JSON.stringify(answer(this.url));
        this.onreadystatechange?.();
      });
    }
  } as never;
  // A script tag it adds is written down and never fetched (jsdom loads none).
  new MutationObserver((records) => {
    for (const record of records)
      for (const node of record.addedNodes)
        if (node instanceof HTMLScriptElement)
          note({ by: "script tag", at: Date.now() - from, url: node.src });
  }).observe(document, { childList: true, subtree: true });

  // The recorder's script by hand, as a bundled app has to, unless this arm lets it load its own.
  if (arm !== "defaults") await import("posthog-js/dist/posthog-recorder.js" as string);
  if (arm !== "defaults") await import("posthog-js/dist/lazy-recorder.js" as string);
  const entry = arm === "defaults" ? "posthog-js" : "posthog-js/dist/module.no-external.js";
  const { default: posthog } = await import(/* @vite-ignore */ entry);
  document.body.innerHTML = "<div id=root><button>Go</button><p>words</p></div>";
  posthog.init("phc_not_a_key", {
    api_host: HOST,
    debug: false,
    ...(arm === "quiet"
      ? {
          autocapture: false,
          capture_pageview: false,
          capture_pageleave: false,
          disable_surveys: true,
          capture_performance: false,
          advanced_disable_flags: true,
          disable_external_dependency_loading: true,
          persistence: "memory",
        }
      : {}),
  });
  await wait(3000);
  note({
    by: "state",
    recording: posthog.sessionRecordingStarted?.(),
    status: posthog.sessionRecording?.status,
    storage: Object.keys(localStorage),
    cookies: document.cookie.split(";").map((one) => one.split("=")[0].trim()),
  });
  document.querySelector("button")?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  document.querySelector("p")?.append(" more");
  await wait(6000);
  note({
    by: "state",
    recording: posthog.sessionRecordingStarted?.(),
    status: posthog.sessionRecording?.status,
  });
});
