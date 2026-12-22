// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { LiveSetting } from "./groups";
import { projectRunsOnSetting, runsOnGroup } from "./runsOn";
import { hearWritten } from "./written";

/** Where each level's setting is, as the store answers (#4536). */
const PLANE = "plane-1" as never;
let asked: [string, Record<string, unknown>][];
let pool: string | null;
let here: boolean;
let project: string | null;
let pools: string[];
let refusal: string | undefined;

beforeEach(() => {
  refusal = undefined;
  asked = [];
  pool = null;
  here = false;
  project = null;
  pools = ["builds"];
  mockIPC((cmd, args) => {
    const given = (args ?? {}) as Record<string, unknown>;
    if (cmd === "chats_run_on") return { pool, here, project, pools };
    if (cmd === "project_chats_run_on") return { pool: project, pools };
    asked.push([cmd, given]);
    if (refusal !== undefined) throw refusal;
    if (cmd === "set_project_chats_run_on") {
      project = (given.pool as string | null) ?? null;
      return { pool: project, pools };
    }
    if (cmd === "set_chats_run_on") {
      pool = (given.pool as string | null) ?? null;
      here = pool === null;
      return { pool, here, project, pools };
    }
    if (cmd === "follow_project_chats_run_on") {
      pool = null;
      here = false;
      return { pool, here, project, pools };
    }
    return undefined;
  });
});

afterEach(() => {
  cleanup();
});

function Control({ setting }: { setting: LiveSetting }) {
  const shown = setting.useControl();
  return shown.control({ id: "control", labelledBy: "control-label" });
}

describe("Runs on at the project (#4536)", () => {
  const setting = () => projectRunsOnSetting(PLANE);

  it("sets the project's pool on this machine, and back", async () => {
    render(<Control setting={setting()} />);
    const machine = await screen.findByRole("radio", { name: /This machine/ });
    await waitFor(() => expect(machine).toBeChecked());
    await userEvent.click(screen.getByRole("radio", { name: /Pool builds/ }));
    await waitFor(() =>
      expect(asked).toEqual([["set_project_chats_run_on", { plane: PLANE, pool: "builds" }]]),
    );
    await waitFor(() => expect(screen.getByRole("radio", { name: /Pool builds/ })).toBeChecked());
    await waitFor(() => expect(machine).not.toBeDisabled());
    await userEvent.click(machine);
    await waitFor(() => expect(project).toBeNull());
  });

  /** How many changes the window heard: Back's chat offers its restart on one (#10161). */
  const heard = () => {
    const told = { times: 0 };
    stopHearing = hearWritten(() => (told.times += 1));
    return told;
  };
  let stopHearing = () => {};
  afterEach(() => stopHearing());

  it("tells the window of a change, so Back's chat can offer to restart", async () => {
    const told = heard();
    render(<Control setting={setting()} />);
    const builds = await screen.findByRole("radio", { name: /Pool builds/ });
    await waitFor(() => expect(builds).not.toBeDisabled());
    expect(told.times).toBe(0);
    await userEvent.click(builds);
    await waitFor(() => expect(told.times).toBe(1));
  });

  it("tells it nothing of a change that was refused", async () => {
    const told = heard();
    render(<Control setting={setting()} />);
    const builds = await screen.findByRole("radio", { name: /Pool builds/ });
    await waitFor(() => expect(builds).not.toBeDisabled());
    refusal = "the pool is gone";
    await userEvent.click(builds);
    await waitFor(() => expect(asked).toHaveLength(1));
    await waitFor(() => expect(builds).not.toBeDisabled());
    expect(told.times).toBe(0);
  });

  it("offers a way to add a pool while there is none", async () => {
    pools = [];
    render(<Control setting={setting()} />);
    expect(await screen.findByRole("button", { name: "Add a pool…" })).toBeInTheDocument();
  });
});

describe("Runs on at a workspace (#4536)", () => {
  const setting = () => runsOnGroup(PLANE, "alpha", true)?.settings[0] as LiveSetting;

  it("follows the project until the person chooses, and says what the project names", async () => {
    project = "builds";
    render(<Control setting={setting()} />);
    const same = await screen.findByRole("radio", { name: /Same as the project/ });
    await waitFor(() => expect(same).toBeChecked());
    expect(same.closest("label") ?? document.body).toHaveTextContent(
      /The project runs on pool builds now/,
    );
  });

  it("keeps This machine apart from following the project", async () => {
    project = "builds";
    render(<Control setting={setting()} />);
    const machine = await screen.findByRole("radio", { name: /^This machine/ });
    await waitFor(() => expect(machine).not.toBeDisabled());
    await userEvent.click(machine);
    await waitFor(() =>
      expect(asked).toEqual([
        ["set_chats_run_on", { plane: PLANE, workspace: "alpha", pool: null }],
      ]),
    );
    await waitFor(() => expect(machine).toBeChecked());
    const same = screen.getByRole("radio", { name: /Same as the project/ });
    await waitFor(() => expect(same).not.toBeDisabled());
    await userEvent.click(same);
    await waitFor(() => expect(asked.at(-1)?.[0]).toBe("follow_project_chats_run_on"));
    await waitFor(() => expect(same).toBeChecked());
  });
});
