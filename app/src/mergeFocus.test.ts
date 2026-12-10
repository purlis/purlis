// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { mergeFocusOf, sayMergeFocus } from "./mergeFocus";

function told(): unknown[] {
  const sent: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "merge_watch_focus") sent.push((args as { focus: unknown }).focus);
    return null;
  });
  return sent;
}

describe("what the window tells the forge poller it shows (W3b, #735)", () => {
  afterEach(() => clearMocks());

  it("maps a Work view, a project in front and anything else to their focus", () => {
    expect(mergeFocusOf({ workView: true, project: "p" })).toBe("work");
    expect(mergeFocusOf({ workView: true, project: undefined })).toBe("work");
    expect(mergeFocusOf({ workView: false, project: "p" })).toBe("workspace");
    expect(mergeFocusOf({ workView: false, project: undefined })).toBe("elsewhere");
  });

  it("says it at once, again when the window gains the focus, and no more once stopped", () => {
    const sent = told();
    const stop = sayMergeFocus("workspace");
    expect(sent).toEqual(["workspace"]);
    window.dispatchEvent(new Event("focus"));
    expect(sent).toEqual(["workspace", "workspace"]);
    stop();
    window.dispatchEvent(new Event("focus"));
    expect(sent).toEqual(["workspace", "workspace"]);
  });

  it("never says hidden: every window hidden is the core's own reading", () => {
    const sent = told();
    for (const workView of [true, false])
      for (const project of ["p", undefined]) sayMergeFocus(mergeFocusOf({ workView, project }))();
    expect(sent).not.toContain("hidden");
  });
});
