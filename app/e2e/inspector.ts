// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [PROBE-10589] Temporary, never merged: WebKitGTK's own inspector, asked over its HTTP server
// (`WEBKIT_INSPECTOR_HTTP_SERVER`) to collect, to say the page's memory by kind and to write a
// heap snapshot. Linux only. What it meets is logged as it comes, so a first run that gets the
// server's shape wrong still says what the shape is.

import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import process from "node:process";
import { gzipSync } from "node:zlib";
import { LOGS, logLine } from "./processes.js";

const AT = "127.0.0.1:9229";

/** The part of `ws` used here, which comes with WebdriverIO and brings no types. */
interface Socket {
  on(event: "open" | "close", heard: () => void): void;
  on(event: "message", heard: (data: Buffer) => void): void;
  on(event: "error", heard: (error: Error) => void): void;
  send(text: string): void;
  close(): void;
}
const WebSocket = createRequire(import.meta.url)("ws") as new (
  url: string,
  options: { maxPayload: number },
) => Socket;

interface Message {
  id?: number;
  method?: string;
  params?: Record<string, unknown>;
  result?: Record<string, unknown>;
  error?: { message?: string };
}

const say = (record: object) => {
  logLine("inspector.jsonl", record);
  console.log(`probe-10589 inspector ${JSON.stringify(record).slice(0, 600)}`);
};

/** The paths of the pages the server lists, from its list's own links, or the one it uses first. */
async function pages(): Promise<string[]> {
  const answered = await fetch(`http://${AT}/`, { signal: AbortSignal.timeout(10_000) });
  const html = await answered.text();
  say({ step: "the list", status: answered.status, html: html.slice(0, 4_000) });
  const found = [...html.matchAll(/\/socket\/\d+\/\d+\/[\w-]+/g)].map(([path]) => path);
  return [...new Set(found)];
}

/** One page's inspector: commands sent to its page target, answers and events heard. */
class Inspector {
  private next = 1;
  private target: string | undefined;
  private readonly waiting = new Map<number, (message: Message) => void>();
  readonly events: Message[] = [];
  private heard = 0;

  private constructor(private readonly socket: Socket) {
    socket.on("message", (data) => this.hear(JSON.parse(data.toString("utf8")) as Message));
  }

  static async on(path: string): Promise<Inspector> {
    const socket = new WebSocket(`ws://${AT}${path}`, { maxPayload: 0x7fffffff });
    const inspector = new Inspector(socket);
    await new Promise<void>((done, failed) => {
      socket.on("open", done);
      socket.on("error", failed);
      setTimeout(() => failed(new Error(`${path} did not open in 10 s`)), 10_000);
    });
    // The page's own target is told of as the connection is made.
    for (let n = 0; n < 50 && inspector.target === undefined; n += 1)
      await new Promise((done) => setTimeout(done, 100));
    say({ step: "connected", path, target: inspector.target ?? "none told of" });
    return inspector;
  }

  private hear(message: Message): void {
    if (this.heard++ < 6) say({ step: "heard", message: JSON.stringify(message).slice(0, 500) });
    if (message.method === "Target.targetCreated") {
      const info = message.params?.targetInfo as { targetId: string; type: string } | undefined;
      if (info?.type === "page") this.target = info.targetId;
      return;
    }
    if (message.method === "Target.dispatchMessageFromTarget") {
      this.hear(JSON.parse(String(message.params?.message)) as Message);
      return;
    }
    if (message.id !== undefined && this.waiting.has(message.id)) {
      // An empty answer to the wrapper itself carries the wrapper's own id, which is never waited on.
      this.waiting.get(message.id)?.(message);
      this.waiting.delete(message.id);
    } else if (message.method !== undefined) this.events.push(message);
    else if (message.error !== undefined) say({ step: "refused", message });
  }

  async ask(method: string, params: object = {}, within = 30_000): Promise<Message> {
    const id = this.next++;
    const answer = new Promise<Message>((done) => this.waiting.set(id, done));
    const command = JSON.stringify({ id, method, params });
    this.socket.send(
      this.target === undefined
        ? command
        : JSON.stringify({
            id: 1_000_000 + id,
            method: "Target.sendMessageToTarget",
            params: { targetId: this.target, message: command },
          }),
    );
    const late = new Promise<Message>((done) =>
      setTimeout(() => done({ error: { message: `no answer in ${within} ms` } }), within),
    );
    const said = await Promise.race([answer, late]);
    if (said.error !== undefined) say({ step: "failed", method, error: said.error });
    return said;
  }

  close(): void {
    this.socket.close();
  }
}

/**
 * Collects, says the page's memory by kind, and writes its heap snapshot to
 * `logs/heap-<label>.json.gz`. A failure is logged and nothing more: the rest of the run stands
 * without it.
 */
export async function heapSnapshot(label: string): Promise<void> {
  if (process.platform !== "linux") return;
  let inspector: Inspector | undefined;
  const from = Date.now();
  try {
    const [path] = await pages();
    inspector = await Inspector.on(path ?? "/socket/1/1/WebPage");
    await inspector.ask("Heap.enable");
    await inspector.ask("Heap.gc", {}, 60_000);
    await inspector.ask("Memory.enable");
    await inspector.ask("Memory.startTracking");
    await new Promise((done) => setTimeout(done, 3_000));
    await inspector.ask("Memory.stopTracking");
    say({
      step: "memory by kind",
      label,
      last: inspector.events.filter((one) => one.method === "Memory.trackingUpdate").slice(-2),
    });
    const { result } = await inspector.ask("Heap.snapshot", {}, 120_000);
    const data = result?.snapshotData;
    if (typeof data === "string") {
      writeFileSync(join(LOGS, `heap-${label}.json.gz`), gzipSync(data, { level: 3 }));
      say({ step: "snapshot", label, bytes: data.length, tookMs: Date.now() - from });
    } else
      say({ step: "no snapshot", label, result: JSON.stringify(result ?? null).slice(0, 500) });
    await inspector.ask("Heap.disable");
  } catch (error) {
    say({ step: "broke", label, error: String(error) });
  } finally {
    inspector?.close();
  }
}
