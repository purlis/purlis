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
import {
  drawn,
  inOrder,
  type Acted,
  type Ask,
  type ChangedFile,
  type Changes,
  type Chat,
  type Conversation,
  type EntryKind,
  type Finished,
  type Marks,
  type Project,
  type Report,
  type Screen,
  type ScreenHistory,
  type Snapshot,
} from "./home";
import { INSTALL, NOW } from "./sample";
import { outcomeSaid, waitSaid } from "./said";

type Shown =
  | { report: Report }
  | { changes: Changes }
  | { conversation: Conversation }
  | { history: ScreenHistory };

type Frame = {
  snapshot?: Snapshot;
  acted?: { acted: Acted };
  change?: {
    moved: { finished?: Finished; marks?: Marks; chat?: Chat; ask?: Ask; projects?: Project[] };
  };
  screen?: { screen: { shown?: Screen; open_on_your_computer?: object } };
  conversation?: { shown: { start?: Conversation; moved?: Conversation } };
  read_answer?: { read: { shown?: Shown } & Record<string, unknown> };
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
  finished: true,
  marks: true,
  projects: true,
  home_name: true,
  approves: true,
};
const CHAT: Required<Record<keyof Chat, true>> = {
  chat: true,
  project: true,
  number: true,
  run: true,
  state: true,
  turn: true,
  name: true,
  project_name: true,
  workspace: true,
  workspace_name: true,
  parent: true,
  kind: true,
  chat_state: true,
  last: true,
  line: true,
  persona: true,
  harness: true,
  branch: true,
  changed: true,
  action: true,
};
const CHANGED = ["files", "added", "removed"];
const PROJECT: Required<Record<keyof Project, true>> = {
  project: true,
  name: true,
  starts: true,
};
const FINISHED: Required<Record<keyof Finished, true>> = { chat: true, says: true, at: true };
const MARKS: Required<Record<keyof Marks, true>> = {
  quiet: true,
  away: true,
  snoozed: true,
  seen: true,
};
const REPORT: Required<Record<keyof Report, true>> = { text: true, at: true };
const CHANGES: Required<Record<keyof Changes, true>> = { base: true, files: true };
const FILE: Required<Record<keyof ChangedFile, true>> = {
  path: true,
  mark: true,
  from: true,
  diff: true,
};
const MARK_WORDS = ["changed", "added", "deleted", "renamed"];
const DIFF_KEYS: Record<string, string[]> = {
  text: ["kind", "base_lines", "head_lines", "hunks"],
  binary: ["kind"],
  "too-large": ["kind", "bytes"],
};
const HUNK_KEYS = ["old_start", "old_lines", "new_start", "new_lines", "lines"];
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
  ask_chat: true,
};

const unknown = (value: object, known: object) =>
  Object.keys(value).filter((key) => !(key in known));

describe("the client protocol's recorded frames", () => {
  const snapshots = frames.flatMap((frame) => frame.snapshot ?? []);
  const acted = frames.flatMap((frame) => frame.acted?.acted ?? []);

  it("hold a snapshot and every kind of outcome", () => {
    expect(snapshots.length).toBeGreaterThan(0);
    expect(new Set(acted.map((one) => Object.keys(one.outcome)[0])).size).toBe(9);
  });

  it("hold no field of a snapshot, a chat or an ask the phone does not know", () => {
    for (const snapshot of snapshots) {
      expect(unknown(snapshot, SNAPSHOT)).toEqual([]);
      for (const chat of snapshot.chats) expect(unknown(chat, CHAT)).toEqual([]);
      for (const ask of snapshot.asks) expect(unknown(ask, ASK)).toEqual([]);
    }
  });

  it("hold no field of a chat, an ask or a project a change brings that the phone does not know", () => {
    const chats = [
      ...snapshots.flatMap((snapshot) => snapshot.chats),
      ...frames.flatMap((frame) => frame.change?.moved.chat ?? []),
    ];
    const asks = frames.flatMap((frame) => frame.change?.moved.ask ?? []);
    const projects = [
      ...snapshots.flatMap((snapshot) => snapshot.projects ?? []),
      ...frames.flatMap((frame) => frame.change?.moved.projects ?? []),
    ];
    expect(projects.length).toBeGreaterThan(0);
    expect(chats.some((chat) => chat.changed !== undefined)).toBe(true);
    for (const chat of chats) {
      expect(unknown(chat, CHAT)).toEqual([]);
      if (chat.changed) expect(Object.keys(chat.changed).sort()).toEqual([...CHANGED].sort());
    }
    for (const ask of asks) expect(unknown(ask, ASK)).toEqual([]);
    for (const project of projects) expect(unknown(project, PROJECT)).toEqual([]);
  });

  it("hold no field of finished work or the person's marks the phone does not know", () => {
    const finished = [
      ...snapshots.flatMap((snapshot) => snapshot.finished ?? []),
      ...frames.flatMap((frame) => frame.change?.moved.finished ?? []),
    ];
    const marks = [
      ...snapshots.flatMap((snapshot) => snapshot.marks ?? []),
      ...frames.flatMap((frame) => frame.change?.moved.marks ?? []),
    ];
    expect(finished.length).toBeGreaterThan(0);
    expect(marks.length).toBeGreaterThan(0);
    for (const one of finished) expect(unknown(one, FINISHED)).toEqual([]);
    for (const one of marks) expect(unknown(one, MARKS)).toEqual([]);
  });

  it("show a watched screen and a page of its history with no field the phone does not know", () => {
    const said = frames.flatMap((frame) => frame.screen?.screen ?? []);
    const screens = said.map((one) => one.shown).filter((one) => one !== undefined);
    const pages = frames.flatMap((frame) => {
      const shown = frame.read_answer?.read.shown;
      return shown !== undefined && "history" in shown ? [shown.history] : [];
    });
    expect(screens.some((one) => one.cursor !== undefined)).toBe(true);
    expect(pages.some((one) => one.earlier !== undefined)).toBe(true);
    for (const one of screens)
      expect(unknown(one, { rows: true, columns: true, cursor: true, learned: true })).toEqual([]);
    expect(screens.some((one) => one.learned !== undefined)).toBe(true);
    for (const one of pages) expect(unknown(one, { rows: true, earlier: true })).toEqual([]);
    // The words the iPhone's bridge says each in (`ScreenSaid`).
    expect([...new Set(said.flatMap((one) => Object.keys(one)))].sort()).toEqual([
      "gone",
      "open_on_your_computer",
      "shown",
      "too_large",
    ]);
  });

  it("answer a read with a report and changes the phone draws as they come", () => {
    const shown = frames.flatMap((frame) => frame.read_answer?.read.shown ?? []);
    const reports = shown.flatMap((one) => ("report" in one ? [one.report] : []));
    const changes = shown.flatMap((one) => ("changes" in one ? [one.changes] : []));
    expect(reports.length).toBeGreaterThan(0);
    expect(changes.length).toBeGreaterThan(0);
    for (const one of reports) expect(unknown(one, REPORT)).toEqual([]);
    for (const one of changes) {
      expect(unknown(one, CHANGES)).toEqual([]);
      for (const file of one.files) {
        expect(unknown(file, FILE)).toEqual([]);
        expect(MARK_WORDS).toContain(file.mark);
        expect(Object.keys(file.diff).sort()).toEqual([...DIFF_KEYS[file.diff.kind]].sort());
        if (file.diff.kind === "text")
          for (const hunk of file.diff.hunks)
            expect(Object.keys(hunk).sort()).toEqual([...HUNK_KEYS].sort());
      }
    }
  });

  it("answer a read of a conversation with entries of every kind the phone knows, and no other", () => {
    // Every field of each kind, said once, so the types and these cannot part.
    const kinds: { [K in EntryKind as keyof K]: Required<Record<keyof K[keyof K], true>> } = {
      sent: { text: true, by: true, action: true, state: true },
      asked: { text: true },
      ran: { line: true, exit: true, failed: true },
      answered: { text: true },
      ask: { ask: true, title: true, outcome: true },
      task: { chat: true, name: true, ended: true },
      withheld: {},
    };
    const read = frames.flatMap((frame) => {
      const shown = frame.read_answer?.read.shown;
      return shown !== undefined && "conversation" in shown ? [shown.conversation] : [];
    });
    // And what a home sends of one that is followed.
    const batches = frames.flatMap(({ conversation }) => {
      const { start, moved } = conversation?.shown ?? {};
      return [start, moved].flatMap((one) => (one === undefined ? [] : [one]));
    });
    expect(batches.length).toBeGreaterThan(1);
    const pages = [...read, ...batches];
    const entries = pages.flatMap((page) => page.entries);
    for (const page of pages)
      expect(
        unknown(page, { entries: true, earlier: true, from_start: true, cursor: true }),
      ).toEqual([]);
    for (const entry of entries) {
      expect(unknown(entry, { id: true, at: true, turn: true, kind: true, at_ms: true })).toEqual(
        [],
      );
      const said = Object.entries(entry.kind);
      expect(said.length).toBe(1);
      for (const [kind, one] of said) {
        expect(Object.keys(kinds)).toContain(kind);
        // `act` is a number no home has ever sent, retired in protocol 1.8 for `action`.
        const isKnown = (field: string) => !(kind === "sent" && field === "act");
        const other = unknown(one as object, kinds[kind as keyof typeof kinds]).filter(isKnown);
        expect(other).toEqual([]);
      }
    }
    const seen = new Set(entries.flatMap((entry) => Object.keys(entry.kind)));
    expect([...seen].sort()).toEqual(Object.keys(kinds).sort());
  });

  it("answer a read the home could not mask with nothing of it", () => {
    const kinds = new Set(
      frames.flatMap((frame) => (frame.read_answer ? Object.keys(frame.read_answer.read) : [])),
    );
    expect([...kinds].sort()).toEqual([
      "gone",
      "open_on_your_computer",
      "refused",
      "shown",
      "too_large",
    ]);
    // And of a chat from before, on a read and on a screen, only that it is.
    for (const [on, said] of [
      ["a read", frames.flatMap((frame) => frame.read_answer?.read.open_on_your_computer ?? [])],
      ["a screen", frames.flatMap((frame) => frame.screen?.screen.open_on_your_computer ?? [])],
    ] as const)
      expect(said, on).toEqual([{}, { from_before: true }, { waits: true }]);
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

describe("a change as the window's diff draws it", () => {
  it("stands each line the home sent where it stood, and blanks where it sent none", () => {
    const diff = drawn({
      kind: "text",
      base_lines: 12,
      head_lines: 13,
      hunks: [
        {
          old_start: 5,
          old_lines: 4,
          new_start: 5,
          new_lines: 5,
          lines: [" five", " six", "-seven", "+SEVEN", "+more", " eight"],
        },
      ],
    });
    if (diff.kind !== "text") throw new Error(diff.kind);
    const base = diff.base.split("\n");
    const head = diff.head.split("\n");
    expect(base.length).toBe(13);
    expect(head.length).toBe(14);
    expect(base.slice(4, 8)).toEqual(["five", "six", "seven", "eight"]);
    expect(head.slice(4, 9)).toEqual(["five", "six", "SEVEN", "more", "eight"]);
    expect(base[0]).toBe("");
    expect(diff.hunks).toEqual([{ oldStart: 7, oldLines: 1, newStart: 7, newLines: 2 }]);
  });

  it("names a run of lines added alone by the line it comes after", () => {
    const diff = drawn({
      kind: "text",
      base_lines: 2,
      head_lines: 3,
      hunks: [
        {
          old_start: 1,
          old_lines: 2,
          new_start: 1,
          new_lines: 3,
          lines: [" one", "+new", " two"],
        },
      ],
    });
    if (diff.kind !== "text") throw new Error(diff.kind);
    expect(diff.base).toBe("one\ntwo\n");
    expect(diff.head).toBe("one\nnew\ntwo\n");
    expect(diff.hunks).toEqual([{ oldStart: 1, oldLines: 0, newStart: 2, newLines: 1 }]);
  });

  it("leaves a file it cannot draw as it came", () => {
    expect(drawn({ kind: "binary" })).toEqual({ kind: "binary" });
    expect(drawn({ kind: "too-large", bytes: 9 })).toEqual({ kind: "too-large", bytes: 9 });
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
