// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { candidatesIn } from "./paneLinks";

/**
 * **A long line is read in time that grows with its length** (#10155): a pane reads every line
 * it shows, and a program may print one of hundreds of thousands of characters. A pattern that
 * looks back over a run of `_` at every place, or reads the line again up to each plural word,
 * takes minutes on such a line. The bound is generous: it fails only on time that grows with the
 * square of the length, never on a slow machine.
 */

const LENGTH = 600_000;
const BOUND_MS = 3_000;

/** `piece` written again and again, to {@link LENGTH} characters. */
const line = (piece: string) => piece.repeat(Math.ceil(LENGTH / piece.length)).slice(0, LENGTH);

const PROSE =
  "Merged PRs 7949 and 7969, see https://a.example/notes and src/paneLinks.ts:12; chat 641 asked about issues 12, 14. ";

describe("a line hundreds of thousands of characters long", () => {
  it.each([
    ["a run of `_`", line("_")],
    ["`1 chats 1 ` again and again", line("1 chats 1 ")],
    ["`#12 PR 7 ` again and again: issues and a list's numbers side by side", line("#12 PR 7 ")],
    ["`chats 1/2 ` again and again: paths that are a list's numbers", line("chats 1/2 ")],
    ["`a/b#1 ` again and again: paths that are an issue's words", line("a/b#1 ")],
    ["prose with links in it", line(PROSE)],
  ])("is read under a generous bound: %s", (_, text) => {
    const started = performance.now();
    candidatesIn(text);
    expect(performance.now() - started).toBeLessThan(BOUND_MS);
  });
});
