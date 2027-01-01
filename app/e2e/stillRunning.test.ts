// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { exitSaid, notRunningSaid } from "./stillRunning.js";

describe("how a chat's run ended", () => {
  it("is its last end's state, cause and exit code", () => {
    expect(
      exitSaid([
        { kind: "started", cause: "start" },
        { kind: "ended", state: "failed", cause: "exited", code: 2 },
        { kind: "started", cause: "reopen" },
        { kind: "ended", state: "completed", cause: "exited", code: 0 },
      ]),
    ).toBe("completed (exited), exit code 0");
  });

  it("says when there was no exit code, as for a signal", () => {
    expect(exitSaid([{ kind: "ended", state: "failed", cause: "exited", code: null }])).toBe(
      "failed (exited), no exit code",
    );
  });

  it("is nothing while the log holds no end, or a start after the last one", () => {
    expect(exitSaid([{ kind: "started", cause: "start" }])).toBeUndefined();
    expect(
      exitSaid([
        { kind: "started", cause: "start" },
        { kind: "ended", state: "completed", cause: "exited", code: 0 },
        { kind: "started", cause: "reopen" },
        { kind: "held" },
      ]),
    ).toBeUndefined();
  });
});

describe("chats that should all be running", () => {
  it("fail with each one's exit and pane text", () => {
    const said = notRunningSaid(1, [
      { session: 1, exit: undefined, text: "streaming" },
      { session: 2, exit: "completed (exited), exit code 0", text: "" },
      {
        session: 3,
        exit: "failed (exited), exit code 1",
        text: "cat: load: Permission denied\n",
      },
    ]);
    expect(said).toContain("2 of 3 chats ended, and 1 fake harnesses run");
    expect(said).toContain("chat 2: completed (exited), exit code 0; its pane shows nothing");
    expect(said).toContain("chat 3: failed (exited), exit code 1");
    expect(said).toContain("cat: load: Permission denied");
  });

  it("fail with the pane of a chat that has not ended, when no harness runs", () => {
    const said = notRunningSaid(0, [{ session: 1, exit: undefined, text: "waiting for a lock" }]);
    expect(said).toContain("0 of 1 chats ended, and 0 fake harnesses run");
    expect(said).toContain("chat 1: its log holds no end");
    expect(said).toContain("waiting for a lock");
  });

  it("carry the end of a long pane, where a program says why it left", () => {
    const text = `${"x".repeat(5000)}the reason`;
    const said = notRunningSaid(0, [{ session: 1, exit: "failed", text }]);
    expect(said).toContain("the reason");
    expect(said.length).toBeLessThan(2200);
  });
});
