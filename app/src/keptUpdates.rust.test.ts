// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { InboxUpdate, UpdateKind } from "./bindings";
import { KIND_SAID, listed } from "./inboxUpdates";

/**
 * **An update the core keeps has a reader** (#10936). The core keeps some updates itself, with no
 * source the window derives them from, so `listed()` is the only place the person can meet one. A
 * kind it leaves out (a doctor finding, #5645, or one drawn only while its source lists it) is an
 * update nobody is ever shown, as "push ask lost" was. This reads the kinds from the app's Rust
 * source, tests left out, so a new update kept under such a kind fails here.
 */
const RUST = resolve(dirname(fileURLToPath(import.meta.url)), "../src-tauri/src");

/** The app's shipped Rust files that make an update of their own. */
const makers = readdirSync(RUST, { recursive: true, encoding: "utf8" })
  .filter((path) => path.endsWith(".rs") && !/(^|[/\\])tests([/\\]|\.rs$)|_tests\.rs$/.test(path))
  // The two halves of the kinds' own names, which make none.
  .filter((path) => path !== "inboxupdates.rs")
  .map((path) => ({ path, text: readFileSync(join(RUST, path), "utf8") }));

const kinds = makers.flatMap(({ path, text }) =>
  [...text.matchAll(/\binboxupdates::Kind::(\w+)/g)].map(([, name]) => ({
    path,
    kind: (name ?? "").replace(/(?<!^)[A-Z]/g, "-$&").toLowerCase() as UpdateKind,
  })),
);

describe("an update the core keeps (#10936)", () => {
  it("is found in the core's source, each under a kind the window knows", () => {
    expect(kinds.map((one) => one.path)).toContain("chatpush.rs");
    for (const { kind } of kinds) expect(Object.keys(KIND_SAID)).toContain(kind);
  });

  it.each(kinds)("is listed in Updates: $kind, kept by $path", ({ kind }) => {
    const kept: InboxUpdate = {
      key: "one",
      kind,
      at: 1,
      session: null,
      chain: [],
      says: "what happened",
      read: false,
    };
    expect(listed([kept], [])).toEqual([kept]);
  });
});
