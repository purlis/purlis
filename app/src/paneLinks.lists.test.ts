// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { candidatesIn } from "./paneLinks";

/**
 * **Lists of numbers in a pane's text** (#10155): `chats 125, 719, 582`, `PRs 7949 and 7969`.
 * Each number is a candidate of its own, handed to the core in the one form its reader knows
 * (`chat 582`, `#7949`, `!7949`), drawn over the number alone, the first with the list's word.
 */

/** `#N`, built from its digits: a quoted `#7819` is what the theme's guard reads as a colour. */
const hash = (digits: number) => `#${digits}`;

/** Each candidate of `line` as `[kind, text, the words it is drawn over]`. */
const read = (line: string) =>
  candidatesIn(line).map((one) => [one.kind, one.text, line.slice(one.start, one.end)]);

describe("a list of chats' numbers", () => {
  it.each([
    ["chats 125, 719, 582", ["chats 125", "719", "582"]],
    ["chats 125 and 719", ["chats 125", "719"]],
    ["chats 125, 719 and 582", ["chats 125", "719", "582"]],
    ["chats 125, 719, and 582", ["chats 125", "719", "582"]],
    ["chat 125, 719", ["chat 125", "719"]],
    ["Chats 125 or 719", ["Chats 125", "719"]],
    ["chats 125, or 719", ["chats 125", "719"]],
    ["chats 125 & 719", ["chats 125", "719"]],
    ["chats 125/719", ["chats 125", "719"]],
    ["chats 641", ["chats 641"]],
  ])("links each number of %j as a chat's", (line, words) => {
    const found = read(line);
    expect(found.map(([, , drawn]) => drawn)).toEqual(words);
    expect(found.map(([kind, text]) => [kind, text])).toEqual(
      words.map((one) => ["chat", `chat ${/\d+$/u.exec(one)?.[0]}`]),
    );
  });

  it("keeps `chat 641` alone as it always was: the word and the number, one candidate", () => {
    expect(candidatesIn("  chat 641 · finished")).toEqual([
      { kind: "chat", text: "chat 641", start: 2, end: 10, words: "chat 641" },
    ]);
  });

  it("ends at anything that is not a separator and a number", () => {
    expect(read("chats 125, 719; 582 later")).toEqual([
      ["chat", "chat 125", "chats 125"],
      ["chat", "chat 719", "719"],
    ]);
    expect(read("chats 125,719")).toEqual([]);
    expect(read("chats 125 and then 719")).toEqual([["chat", "chat 125", "chats 125"]]);
  });

  it("never reads #641, a leading zero, ten digits or a version as a chat's number", () => {
    const chats = (line: string) => candidatesIn(line).filter((one) => one.kind === "chat");
    for (const line of [
      "chat #641",
      "chats 0641",
      "chat 1234567890",
      "chat 1.97",
      "chats v1.2",
      "groupchat 641",
      "chats 641x",
      "3 chats",
    ])
      expect(chats(line), line).toEqual([]);
    // A number with a leading zero ends the list before it.
    expect(read("chats 125, 0719")).toEqual([["chat", "chat 125", "chats 125"]]);
    // A `#` number after a list of chats is an issue's, and ends the list.
    expect(read("chats 125, #719")).toEqual([
      ["chat", "chat 125", "chats 125"],
      ["issue", hash(719), hash(719)],
    ]);
  });
});

describe("a list of issues' or pull requests' numbers", () => {
  it.each([
    ["PR 7949", "!", ["PR 7949"]],
    ["PRs 7949, 7969", "!", ["PRs 7949", "7969"]],
    ["pull request 7949", "!", ["pull request 7949"]],
    ["Pull requests 7949 and 7969", "!", ["Pull requests 7949", "7969"]],
    ["MR 12", "!", ["MR 12"]],
    ["pr 12", "!", ["pr 12"]],
    ["prs 12 and 14", "!", ["prs 12", "14"]],
    ["mr 12", "!", ["mr 12"]],
    ["MRs 12, 14", "!", ["MRs 12", "14"]],
    ["merge requests 12 or 14", "!", ["merge requests 12", "14"]],
    ["issue 7819", "#", ["issue 7819"]],
    ["Issues 7819 and 7930", "#", ["Issues 7819", "7930"]],
    ["issues 7819, 7930, and 8000", "#", ["issues 7819", "7930", "8000"]],
  ])("links each number of %j as %s and its number", (line, mark, words) => {
    const found = read(line);
    expect(found.map(([, , drawn]) => drawn)).toEqual(words);
    expect(found.map(([kind, text]) => [kind, text])).toEqual(
      words.map((one) => ["issue", `${mark}${/\d+$/u.exec(one)?.[0]}`]),
    );
  });

  it("says each number as a person reads it, with the list's word made singular", () => {
    const words = (line: string) => candidatesIn(line).map((one) => one.words);
    expect(words("PRs 7949 and #7969")).toEqual(["PR 7949", "PR #7969"]);
    expect(words("Merge requests 12, 14")).toEqual(["Merge request 12", "Merge request 14"]);
    expect(words("chats **125**, 719")).toEqual(["chat 125", "chat 719"]);
  });

  it("hands a request list's #N on as the request's, so GitLab opens its merge request", () => {
    expect(read("PRs #7949 and #7969")).toEqual([
      ["issue", "!7949", "PRs #7949"],
      ["issue", "!7969", hash(7969)],
    ]);
    expect(read("MRs #12, #14")).toEqual([
      ["issue", "!12", "MRs #12"],
      ["issue", "!14", "#14"],
    ]);
    expect(read("PRs 7949 and #7969")).toEqual([
      ["issue", "!7949", "PRs 7949"],
      ["issue", "!7969", hash(7969)],
    ]);
  });

  it("leaves a number written #N as the issue's number it already was", () => {
    expect(read("issues #7819, #7930")).toEqual([
      ["issue", hash(7819), hash(7819)],
      ["issue", hash(7930), hash(7930)],
    ]);
    expect(read("#7819, #7930")).toEqual([
      ["issue", hash(7819), hash(7819)],
      ["issue", hash(7930), hash(7930)],
    ]);
    // Bare and written numbers mixed: each links, the written one as it stands.
    expect(read("issues 7819 and #7930")).toEqual([
      ["issue", hash(7819), "issues 7819"],
      ["issue", hash(7930), hash(7930)],
    ]);
  });

  it("never changes kind partway: `chat 5 and PR 6` is two lists", () => {
    expect(read("chat 5 and PR 6")).toEqual([
      ["chat", "chat 5", "chat 5"],
      ["issue", "!6", "PR 6"],
    ]);
    expect(read("issues 1, 2 and chats 3, 4")).toEqual([
      ["issue", "#1", "issues 1"],
      ["issue", "#2", "2"],
      ["chat", "chat 3", "chats 3"],
      ["chat", "chat 4", "4"],
    ]);
  });

  it("reads a list's word after another number, a time or an issue's number", () => {
    expect(read("see #10155 chat 641")).toEqual([
      ["issue", hash(10155), hash(10155)],
      ["chat", "chat 641", "chat 641"],
    ]);
    expect(read("at 17:01 chat 641")).toEqual([["chat", "chat 641", "chat 641"]]);
    expect(read("issue 10155 PR 10158")).toEqual([
      ["issue", hash(10155), "issue 10155"],
      ["issue", "!10158", "PR 10158"],
    ]);
    expect(read("2026-12-21 PR 10158 merged")).toEqual([["issue", "!10158", "PR 10158"]]);
  });

  it("reads no count, version, other tracker's key or other word as one", () => {
    for (const line of [
      "3 PRs",
      "3 PRs merged",
      "Merged 3 PRs 2 days ago",
      "opened 4 chats 10 minutes ago",
      "2 chats 5 and 6",
      "PR-1234",
      "JIRA PR-1234",
      "PR 1.97",
      "PR v1.2",
      "PR 0123",
      "pR 12",
      "Pr 12",
      "tickets 12, 14",
      "commits 12 and 14",
      "issue12",
      "PRs12",
    ])
      expect(read(line), line).toEqual([]);
  });
});

describe("a list's numbers inside an address or a path", () => {
  it("are the address's or the path's", () => {
    // An address's last word opens no list after it.
    expect(read("https://x.example/chats 125, 719").map(([kind]) => kind)).toEqual(["url"]);
    expect(read("https://x.example/PR%207949,7969").map(([kind]) => kind)).toEqual(["url"]);
    expect(read("see notes/PR 12/plan.md").map(([kind, text]) => [kind, text])).toEqual([
      ["file", "notes/PR"],
      ["file", "12/plan.md"],
    ]);
    // A path's words that are a list's numbers and its own (`5/notes.md`) stay the path's: the
    // core looks for the file, as it does for any path's words.
    expect(read("PR 12/x").map(([kind, text]) => [kind, text])).toEqual([["file", "12/x"]]);
    expect(read("chat 5/notes.md").map(([kind, text]) => [kind, text])).toEqual([
      ["file", "5/notes.md"],
    ]);
  });
});
