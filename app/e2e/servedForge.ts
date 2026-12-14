// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { type ChildProcess, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { built, THE_RUNS_SERVED_FORGE, THE_RUNS_TREE } from "./harness.js";

/**
 * **The fake forge behind the real window** (#9501): `crates/fake-forge`, served over loopback
 * by `fake-harness --serve-forge`, which the scenario jobs already build beside the app.
 *
 * While a spec serves it, the `e2e` build sends the window's forge calls to it
 * (`SERVED_FORGE` in `src-tauri/src/e2eforge.rs`), and the window's pushes too (its push route,
 * `push_route` there). Never through the run's git config: a push refuses a clone whose config
 * rewrites where pushes go. Unlike a recording it keeps state as a forge does: a push
 * opens a request, its CI runs as the spec scripted it, and a merge closes the issue it names.
 * It serves `acme/app` on github.com (and `group/proj` on gitlab.com), its bare repo holding one
 * commit on `main`.
 */
export type ServedForge = {
  /** The server's root, such as `http://127.0.0.1:53817`. */
  root: string;
  /** The bare repo it serves `acme/app` from, which a spec clones its project's clone from. */
  bare: string;
  /** Asks GitHub's REST for `acme/app`, at `path` under `repos/acme/app/`, as a person's client would. */
  github(method: string, path: string, body?: unknown): Promise<unknown>;
  /** The CI a push to `branch` runs from now on: one job ending `conclusion`. */
  ciOnPush(branch: string, job: string, conclusion: "success" | "failure"): Promise<void>;
  /** Moves the fake's clock on. */
  advance(seconds: number): Promise<void>;
  /** Every request the fake had no answer for. */
  unknown(): Promise<string[]>;
  /** Ends the server, and the window's calls go back to the recording. */
  stop(): void;
};

/** The URL `path` of `host` is served at under `root`: its `https://` spelled `<root>/`. */
export function servedAt(root: string, host: string, path: string): string {
  return `${root.replace(/\/$/, "")}/${host}/${path.replace(/^\//, "")}`;
}

async function asked(url: string, method: string, body?: unknown): Promise<unknown> {
  const answer = await fetch(url, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await answer.text();
  if (!answer.ok) throw new Error(`${method} ${url}: ${answer.status} ${text}`);
  return text === "" ? undefined : JSON.parse(text);
}

/**
 * **Starts the served forge**, and answers once it listens and the run's file names it. A spec
 * stops it in its `after`.
 */
export async function serveTheForge(): Promise<ServedForge> {
  rmSync(THE_RUNS_SERVED_FORGE, { force: true });
  const dir = mkdtempSync(join(THE_RUNS_TREE, "served-forge-"));
  const child: ChildProcess = spawn(
    built("fake-harness"),
    ["--serve-forge", dir, "--forge-named-in", THE_RUNS_SERVED_FORGE],
    { stdio: ["ignore", "ignore", "inherit"] },
  );
  let ended = "";
  child.on("exit", (code, signal) => {
    ended = `the served forge ended (${code ?? signal})`;
  });
  const by = Date.now() + 30_000;
  while (!existsSync(THE_RUNS_SERVED_FORGE) && ended === "") {
    if (Date.now() > by) {
      child.kill();
      throw new Error("the served forge never said where it listens");
    }
    await new Promise((settle) => setTimeout(settle, 100));
  }
  if (ended !== "") throw new Error(ended);
  const { root } = JSON.parse(readFileSync(THE_RUNS_SERVED_FORGE, "utf8")) as { root: string };
  const control = (path: string) => servedAt(root, "_fake", path);
  return {
    root,
    bare: join(dir, "forge.git"),
    github: (method, path, body) =>
      asked(servedAt(root, "api.github.com", `repos/acme/app/${path}`), method, body),
    ciOnPush: async (branch, job, conclusion) => {
      await asked(control("ci"), "POST", {
        branch,
        workflow: "CI",
        queued_seconds: 0,
        jobs: [{ name: job, conclusion, seconds: 0 }],
      });
    },
    advance: async (seconds) => {
      await asked(control("clock"), "POST", { advance_seconds: seconds });
    },
    unknown: async () => (await asked(control("unknown"), "GET")) as string[],
    stop: () => {
      rmSync(THE_RUNS_SERVED_FORGE, { force: true });
      child.kill();
    },
  };
}
