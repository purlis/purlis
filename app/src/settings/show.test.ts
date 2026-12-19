// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { hearSettingsShown, showSettings, type SettingsAt } from "./show";

describe("the one way into Settings (#9997)", () => {
  const stops: (() => void)[] = [];
  afterEach(() => {
    for (const stop of stops.splice(0)) stop();
  });

  it("reaches the window with the level, project, workspace, link and origin it was given", () => {
    const heard: SettingsAt[] = [];
    stops.push(hearSettingsShown((at) => heard.push(at)));

    showSettings({
      level: "workspace",
      plane: "/p",
      workspace: "ide",
      link: { group: "workspace.repos", workspace: "ide" },
      origin: { plane: "/p", chat: 7 },
    });

    expect(heard).toEqual([
      {
        level: "workspace",
        plane: "/p",
        workspace: "ide",
        link: { group: "workspace.repos", workspace: "ide" },
        origin: { plane: "/p", chat: 7 },
      },
    ]);
  });

  it("carries no origin for a way in that is not a chat's", () => {
    const heard: SettingsAt[] = [];
    stops.push(hearSettingsShown((at) => heard.push(at)));

    showSettings({ level: "you" });

    expect(heard).toEqual([{ level: "you" }]);
  });

  it("does nothing with no window hearing, and nothing more once the window stops", () => {
    expect(() => showSettings({ level: "project", plane: "/p" })).not.toThrow();

    const heard: SettingsAt[] = [];
    const stop = hearSettingsShown((at) => heard.push(at));
    stop();
    showSettings({ level: "project", plane: "/p" });

    expect(heard).toEqual([]);
  });
});
