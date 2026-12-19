// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import type { ChatLogRow } from "./bindings";
import { ChatLogRows } from "./ChatLogTab";
import { type AskRow, askSaid, endSaid, startSaid } from "./chatLog";

/**
 * **The Chat log's rows in words** (R-227's row, R-233, R-310; T1-27), as its stories draw
 * them: the start row is one line built from the start event's four fields, never from the
 * chat; the end row says the result.
 */

afterEach(cleanup);

type Started = Extract<ChatLogRow, { kind: "started" }>;
type Ended = Extract<ChatLogRow, { kind: "ended" }>;

const started = (over: Partial<NonNullable<Started["protection"]>> = {}): Started => ({
  kind: "started",
  at: "2026-11-13T09:00:00Z",
  cause: "start",
  protection: {
    layers: [{ layer: "sandbox", level: "off", tier: "chat" }],
    charter_commit: "9b1d2e3f4a",
    charter_file: "purlis.toml",
    charter_dirty: true,
    answers_in_force: 2,
    ...over,
  },
});

const ended = (over: Partial<Ended>): Ended => ({
  kind: "ended",
  at: "2026-11-13T10:00:00Z",
  state: "completed",
  cause: "exited",
  code: 0,
  ...over,
});

describe("the Chat log start row is one line built from the start event", () => {
  it("says each of the four fields as the event recorded them", () => {
    expect(startSaid(started())).toBe(
      "Started · No sandbox, set by you for this chat only · purlis.toml at 9b1d2e3, with changes not committed · 2 answers in force",
    );
    expect(
      startSaid(
        started({
          layers: [{ layer: "sandbox", level: "on", tier: "policy" }],
          charter_commit: "unknown",
          charter_dirty: false,
          answers_in_force: 0,
        }),
      ),
    ).toBe(
      "Started · Full sandbox, set by an administrator's policy · purlis.toml's commit not known · no answers in force",
    );
  });

  // Q280. Mutation caught: the file named as `purlis.toml` whatever the plane has, which says
  // a `charter.toml` plane's commit is of a file it does not have.
  it("names the plane's own file the start recorded the commit of", () => {
    expect(startSaid(started({ charter_file: "charter.toml" }))).toContain(
      "charter.toml at 9b1d2e3, with changes not committed",
    );
    expect(startSaid(started({ charter_file: "charter.toml", charter_commit: "none" }))).toContain(
      "charter.toml in no commit",
    );
    expect(
      startSaid(started({ charter_file: "charter.toml", charter_commit: "unknown" })),
    ).toContain("charter.toml's commit not known");
    expect(startSaid(started())).not.toContain("charter.toml");
  });

  it("says a start that recorded none, or a tier this version does not know, as such", () => {
    expect(startSaid({ ...started(), protection: null })).toBe(
      "Started · what protected it was not recorded",
    );
    expect(
      startSaid(started({ layers: [{ layer: "sandbox", level: "floor", tier: "workspace" }] })),
    ).toContain("Basic sandbox, set by a tier this version does not know");
  });

  it("says a layer whose setter the event could not tell as not known", () => {
    expect(
      startSaid(started({ layers: [{ layer: "sandbox", level: "on", tier: "unknown" }] })),
    ).toContain("Full sandbox, who set it is not known");
  });
});

describe("the Chat log lists the chat end and its result", () => {
  it("says a done chat and a failed one apart", () => {
    expect(endSaid(ended({}))).toBe("Ended · done");
    expect(endSaid(ended({ state: "failed", code: 3 }))).toBe("Ended · failed, exit code 3");
    expect(endSaid(ended({ state: "failed", cause: "host-crash", code: null }))).toBe(
      "Ended · failed, as purlis stopped while it ran",
    );
    expect(endSaid(ended({ state: "stopped", cause: "operator", code: null }))).toBe(
      "Ended · stopped by you",
    );
  });

  it("says a run the project's settings replaced was started again, never closed (Q247)", () => {
    expect(endSaid(ended({ state: "completed", cause: "superseded", code: null }))).toBe(
      "Ended · started again because the project's settings changed",
    );
  });

  it("says a run the person hibernated as that, and its wake as a start (#7630)", () => {
    expect(endSaid(ended({ state: "completed", cause: "hibernated", code: null }))).toBe(
      "Ended · hibernated by you",
    );
    expect(startSaid({ ...started(), cause: "wake", protection: null })).toBe(
      "Woken in its conversation · what protected it was not recorded",
    );
  });

  it("draws its own timeline, the start first and the end last, with no live region", () => {
    render(
      <ChatLogRows name="steward 3" rows={[started(), ended({ state: "failed", code: 3 })]} />,
    );

    const rows = within(screen.getByRole("list", { name: "Chat log of steward 3" })).getAllByRole(
      "listitem",
    );
    expect(rows.map((row) => row.textContent)).toEqual([
      "2026-11-13 09:00 UTCStarted · No sandbox, set by you for this chat only · purlis.toml at 9b1d2e3, with changes not committed · 2 answers in force",
      "2026-11-13 10:00 UTCEnded · failed, exit code 3",
    ]);
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.queryByRole("log")).toBeNull();
  });
});

describe("a held merge the forge settled says why it was put away (#9038)", () => {
  const settled = (answer: string): AskRow => ({
    kind: "ask",
    at: "2026-12-05T03:00:00Z",
    ask: "hold",
    answered: {
      kind: "ask_answered",
      at: "2026-12-05T03:10:00Z",
      ask: "hold",
      answer,
      by: "forge",
    },
  });

  it("says the forge already had it in the merge queue", () => {
    expect(askSaid(settled("already_queued"))).toBe(
      "Asked you about an action purlis held · Put away: the forge already had it in the merge queue",
    );
  });

  it("says the forge had already merged it", () => {
    expect(askSaid(settled("already_merged"))).toBe(
      "Asked you about an action purlis held · Put away: the forge had already merged it",
    );
  });

  it("says it was closed without merging (#8659)", () => {
    expect(askSaid(settled("already_closed"))).toBe(
      "Asked you about an action purlis held · Put away: it was closed without merging",
    );
  });

  it("says a push moved it past the head the chat pinned (#9070)", () => {
    expect(askSaid(settled("head_moved"))).toBe(
      "Asked you about an action purlis held · Put away: a push moved it past the head the chat pinned",
    );
  });

  it("says it conflicts with its base, which its branch must take first (#9845)", () => {
    expect(askSaid(settled("conflicts"))).toBe(
      "Asked you about an action purlis held · Put away: it conflicts with its base, which its branch must take first",
    );
  });

  it("never says a person answered it", () => {
    for (const answer of [
      "already_queued",
      "already_merged",
      "already_closed",
      "head_moved",
      "conflicts",
    ]) {
      expect(askSaid(settled(answer))).not.toMatch(/by you/);
    }
  });
});
