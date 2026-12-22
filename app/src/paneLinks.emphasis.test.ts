// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { candidatesIn } from "./paneLinks";

/**
 * **Links inside Markdown's emphasis**: a harness writes `_chat 641_`, `**#7819**` or
 * `~~PR 12~~`, and the link is the words inside, never the markers around them. `_` counts as a
 * marker only at a word's edge, as CommonMark's flanking rules read it, so `snake_case_7` and
 * `foo_#12` link nothing.
 */

/** Each candidate of `line` as `[kind, text, the words it is drawn over]`. */
const read = (line: string) =>
  candidatesIn(line).map((one) => [one.kind, one.text, line.slice(one.start, one.end)]);

/** `#N`, built from its digits: a quoted `#7819` is what the theme's guard reads as a colour. */
const hash = (digits: number) => `#${digits}`;

const MARKERS = ["*", "**", "***", "_", "__", "`", "~~", "**_", "_**", "~~**"];

/** `inner` between `open` and the same markers closing, in reverse order. */
const wrapped = (open: string, inner: string) => `${open}${inner}${[...open].reverse().join("")}`;

describe("a chat's number inside emphasis", () => {
  it.each(MARKERS)("links only `chat 641` inside %j", (open) => {
    expect(read(`see ${wrapped(open, "chat 641")} now`)).toEqual([
      ["chat", "chat 641", "chat 641"],
    ]);
  });
});

describe("an issue's or a pull request's number inside emphasis", () => {
  it.each(MARKERS)("links only the issue's number inside %j", (open) => {
    expect(read(`fixed in ${wrapped(open, hash(7819))}.`)).toEqual([
      ["issue", hash(7819), hash(7819)],
    ]);
  });

  it.each(MARKERS)("links only `purlis/purlis#7819` inside %j", (open) => {
    expect(read(`see ${wrapped(open, "purlis/purlis#7819")}`)).toEqual([
      ["issue", "purlis/purlis#7819", "purlis/purlis#7819"],
    ]);
  });

  it.each(MARKERS)("links only `PR 12` inside %j", (open) => {
    expect(read(`opened ${wrapped(open, "PR 12")}`)).toEqual([["issue", "!12", "PR 12"]]);
  });
});

describe("an underscore inside a word", () => {
  it.each([
    "snake_case_7",
    "foo_#12",
    "a_chat 5",
    "my__chat 5",
    "chat 5_x",
    "#12_foo",
    "issue_#12_",
    "x__PR 12",
  ])("is no emphasis: %j links no chat, issue or request", (line) => {
    expect(read(line).filter(([kind]) => kind !== "file")).toEqual([]);
  });

  it("stays part of a path's words", () => {
    expect(read("open src/snake_case/_draft_.md now")).toEqual([
      ["file", "src/snake_case/_draft_.md", "src/snake_case/_draft_.md"],
    ]);
  });
});

describe("a list of numbers inside emphasis", () => {
  it.each([
    ["**chats 125, 719**", "chat", ["chats 125", "719"]],
    ["_chats 125, 719_", "chat", ["chats 125", "719"]],
    ["__chats 125 and 719__", "chat", ["chats 125", "719"]],
    ["_PRs 7949 and 7969_", "issue", ["PRs 7949", "7969"]],
    ["**_PRs 7949, 7969_**", "issue", ["PRs 7949", "7969"]],
    ["~~issues 12/13~~", "issue", ["issues 12", "13"]],
    ["`chats 125, 719`", "chat", ["chats 125", "719"]],
  ])("links each number of %j and none of its markers", (line, kind, words) => {
    expect(read(`see ${line} now`).map(([k, , drawn]) => [k, drawn])).toEqual(
      words.map((one) => [kind, one]),
    );
  });

  it.each([
    ["**#7819**, **#7930**", [hash(7819), hash(7930)]],
    ["_#7819_ and _#7930_", [hash(7819), hash(7930)]],
    ["issues **#7819**, **#7930**", [hash(7819), hash(7930)]],
  ])("links each emphasised number of %j alone", (line, words) => {
    expect(read(line).map(([, , drawn]) => drawn)).toEqual(words);
  });

  it.each([
    ["chats **125**, **719**", "chat", ["125", "719"]],
    ["PRs _7949_ and _7969_", "issue", ["7949", "7969"]],
    ["chats 125, **719** and ~~582~~", "chat", ["chats 125", "719", "582"]],
  ])("links each emphasised number of %j alone, never its markers", (line, kind, words) => {
    expect(read(line).map(([k, , drawn]) => [k, drawn])).toEqual(words.map((one) => [kind, one]));
  });

  it("hands the core each emphasised number in the form its reader knows", () => {
    expect(read("chats **125**, _719_").map(([, text]) => text)).toEqual(["chat 125", "chat 719"]);
    expect(read("PRs _7949_ and _7969_").map(([, text]) => text)).toEqual(["!7949", "!7969"]);
  });
});

describe("a tilde alone", () => {
  it("is no marker in a list: `chats ~125` is about so many, not a chat", () => {
    expect(read("chats ~125")).toEqual([]);
  });
});
