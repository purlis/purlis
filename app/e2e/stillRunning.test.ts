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

  it("says when the log holds no end", () => {
    expect(exitSaid([{ kind: "started", cause: "start" }])).toBe("its log holds no end");
  });
});

describe("chats that should all be running", () => {
  it("fail with each one's exit and pane text", () => {
    const said = notRunningSaid(1, [
      { session: 1, running: true, exit: "its log holds no end", text: "streaming" },
      { session: 2, running: false, exit: "completed (exited), exit code 0", text: "" },
      {
        session: 3,
        running: false,
        exit: "failed (exited), exit code 1",
        text: "cat: load: Permission denied\n",
      },
    ]);
    expect(said).toContain("1 of 3 chats are running, on 1 fake harnesses");
    expect(said).toContain(
      "chat 2: not running, completed (exited), exit code 0; its pane shows nothing",
    );
    expect(said).toContain("chat 3: not running, failed (exited), exit code 1");
    expect(said).toContain("cat: load: Permission denied");
  });

  it("fail with the pane of a chat the app says runs, when no harness does", () => {
    const said = notRunningSaid(0, [
      { session: 1, running: true, exit: "its log holds no end", text: "waiting for a lock" },
    ]);
    expect(said).toContain("1 of 1 chats are running, on 0 fake harnesses");
    expect(said).toContain("chat 1: running, its log holds no end");
    expect(said).toContain("waiting for a lock");
  });

  it("carry the end of a long pane, where a program says why it left", () => {
    const text = `${"x".repeat(5000)}the reason`;
    const said = notRunningSaid(0, [{ session: 1, running: false, exit: "", text }]);
    expect(said).toContain("the reason");
    expect(said.length).toBeLessThan(2200);
  });
});
