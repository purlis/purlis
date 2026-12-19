// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
/**
 * **The phone's shapes are the protocol's** (#9763): `home.ts` writes the client protocol's
 * snapshot, asks and outcomes by hand, so the crate's own recorded frames
 * (`crates/client-protocol/tests/fixtures/client-protocol.jsonl`) are read here. A field or an
 * outcome the crate adds fails this until the phone knows it.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { inOrder, type Acted, type Ask, type Chat, type Snapshot } from "./home";
import { INSTALL, NOW } from "./sample";
import { outcomeSaid, waitSaid } from "./said";

type Frame = {
  snapshot?: Snapshot;
  acted?: { acted: Acted };
};

const frames = readFileSync(
  join(process.cwd(), "../crates/client-protocol/tests/fixtures/client-protocol.jsonl"),
  "utf8",
)
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line) as Frame);

// Every field the phone knows, said once as a value so the types and these cannot part.
const SNAPSHOT: Required<Record<keyof Snapshot, true>> = {
  home: true,
  store: true,
  epoch: true,
  revision: true,
  now: true,
  chats: true,
  asks: true,
};
const CHAT: Required<Record<keyof Chat, true>> = {
  chat: true,
  project: true,
  number: true,
  run: true,
  state: true,
  turn: true,
};
const ASK: Required<Record<keyof Ask, true>> = {
  project: true,
  ask: true,
  chat: true,
  digest: true,
  chain: true,
  says: true,
  choices: true,
  answer_on_your_computer: true,
  risk: true,
  since: true,
  expires: true,
  timed_out: true,
};

const unknown = (value: object, known: object) =>
  Object.keys(value).filter((key) => !(key in known));

describe("the client protocol's recorded frames", () => {
  const snapshots = frames.flatMap((frame) => frame.snapshot ?? []);
  const acted = frames.flatMap((frame) => frame.acted?.acted ?? []);

  it("hold a snapshot and every kind of outcome", () => {
    expect(snapshots.length).toBeGreaterThan(0);
    expect(new Set(acted.map((one) => Object.keys(one.outcome)[0])).size).toBe(8);
  });

  it("hold no field of a snapshot, a chat or an ask the phone does not know", () => {
    for (const snapshot of snapshots) {
      expect(unknown(snapshot, SNAPSHOT)).toEqual([]);
      for (const chat of snapshot.chats) expect(unknown(chat, CHAT)).toEqual([]);
      for (const ask of snapshot.asks) expect(unknown(ask, ASK)).toEqual([]);
    }
  });

  it("say each outcome in words of its own, and that one was sent only where it was done", () => {
    const kinds = new Map(acted.map((one) => [Object.keys(one.outcome)[0], one]));
    const said = [...kinds.values()].map((one) => outcomeSaid(one.outcome, "Allow once"));
    expect(new Set(said).size).toBe(kinds.size);
    for (const one of kinds.values())
      expect(outcomeSaid(one.outcome, "Allow once").startsWith("Answered:")).toBe(
        one.class === "done",
      );
  });
});

describe("the order asks are read in", () => {
  it("puts one that timed out with those that never do", () => {
    const soon = { ...INSTALL, ask: "soon", expires: NOW + 60, since: NOW };
    const over = { ...INSTALL, ask: "over", expires: NOW - 60, timed_out: NOW - 60, since: NOW };
    const old = { ...INSTALL, ask: "old", expires: undefined, since: NOW - 900 };
    expect(inOrder([over, old, soon]).map((ask) => ask.ask)).toEqual(["soon", "old", "over"]);
  });
});

describe("how long an ask has", () => {
  it("is said from the home's clock", () => {
    expect(waitSaid(INSTALL, NOW)).toBe("Asked 2m ago · 8m left to answer");
    expect(waitSaid({ ...INSTALL, timed_out: NOW }, NOW)).toBe(
      "Asked 2m ago · The chat stopped waiting",
    );
  });
});
