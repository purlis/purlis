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
  it("are no failure when every one runs its harness", () => {
    expect(notRunningSaid(10, 10, [])).toBeUndefined();
  });

  it("fail with each dead one's exit and pane text", () => {
    const said = notRunningSaid(3, 1, [
      { session: 2, exit: "completed (exited), exit code 0", text: "" },
      { session: 3, exit: "failed (exited), exit code 1", text: "cat: load: Permission denied\n" },
    ]);
    expect(said).toContain("1 of 3 chats are running, on 1 fake harnesses");
    expect(said).toContain("chat 2: completed (exited), exit code 0; its pane shows nothing");
    expect(said).toContain("chat 3: failed (exited), exit code 1");
    expect(said).toContain("cat: load: Permission denied");
  });

  it("fail when the app says they run and their harnesses do not", () => {
    expect(notRunningSaid(10, 0, [])).toContain("10 of 10 chats are running, on 0 fake harnesses");
  });

  it("carry the end of a long pane, where a program says why it left", () => {
    const text = `${"x".repeat(5000)}the reason`;
    const said = notRunningSaid(1, 0, [{ session: 1, exit: "", text }]);
    expect(said).toContain("the reason");
    expect(said?.length).toBeLessThan(2200);
  });
});
