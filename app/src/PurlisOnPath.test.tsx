// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import type { CliOnPath, OnboardingProgress } from "./bindings";
import { forgetDismissals } from "./dismissals";
import { NOT_IN_TERMINAL, PurlisOnPathNotice, PurlisOnPathRow } from "./PurlisOnPath";
import { forgetOnPath, installOnPath } from "./terminalPath";
import { thisMachineGroup } from "./settings/thisMachine";
import { LiveRow } from "./settings/settingsStory.testkit";
import type { LiveSetting } from "./settings/groups";

/** **`purlis` in the person's terminal** (#10582): offered at first run or once in Notices, and
 *  kept in Settings. The core is faked at its command boundary. */

afterEach(() => {
  cleanup();
  clearMocks();
  forgetDismissals();
  forgetOnPath();
});

const NOWHERE: CliOnPath = { found: null, unavailable: null };
const LINK = "/usr/local/bin/purlis";
const CLOSED = "purlis is not on your PATH: the password dialog was closed.";
const INSTALL = { name: "Install purlis command in PATH" };

const DONE: OnboardingProgress = {
  step: "welcome",
  door: null,
  signing_in: false,
  git_missing: false,
  made: null,
  finished_once: true,
};

/** A machine: where `purlis` is, how the install ends, and what is kept of its first run. */
function machine({
  at = NOWHERE,
  install = () => Promise.resolve("On PATH"),
  place = DONE,
  recents = 0,
  seen = false,
}: {
  at?: CliOnPath;
  install?: () => Promise<string>;
  place?: OnboardingProgress | null;
  recents?: number;
  seen?: boolean;
} = {}) {
  const sent: string[] = [];
  let standing = at;
  mockIPC((cmd) => {
    sent.push(cmd);
    if (cmd === "cli_on_path") return standing;
    if (cmd === "install_cli_on_path")
      return install().then((said) => {
        standing = { found: LINK, unavailable: null };
        return said;
      });
    if (cmd === "onboarding_progress") return place;
    if (cmd === "recent_planes")
      return { planes: Array.from({ length: recents }, () => ({})), dropped: [], forgetful: null };
    if (cmd === "seen_on_this_machine") return seen;
    return null;
  });
  return (cmd: string) => sent.filter((one) => one === cmd).length;
}

describe("first run's row", () => {
  it("offers the install and never opens the password dialog by itself", async () => {
    const sent = machine();
    render(<PurlisOnPathRow />);
    expect(await screen.findByRole("button", INSTALL)).toBeVisible();
    expect(
      screen.getByText(/You can also do this later in Settings › You › This machine\./),
    ).toBeVisible();
    expect(sent("install_cli_on_path")).toBe(0);
  });

  it("is not drawn where a terminal already finds purlis", async () => {
    const sent = machine({ at: { found: "/opt/homebrew/bin/purlis", unavailable: null } });
    const { container } = render(<PurlisOnPathRow />);
    await waitFor(() => expect(sent("cli_on_path")).toBe(1));
    expect(container).toBeEmptyDOMElement();
    expect(sent("see_on_this_machine")).toBe(0);
  });

  it("is not drawn where the window cannot put it there", async () => {
    const sent = machine({ at: { found: null, unavailable: "on macOS only" } });
    const { container } = render(<PurlisOnPathRow />);
    await waitFor(() => expect(sent("cli_on_path")).toBe(1));
    expect(container).toBeEmptyDOMElement();
  });

  it("waits for macOS on a press, sends one install however often it is pressed, then says where it is", async () => {
    let finish: (said: string) => void = () => undefined;
    const sent = machine({ install: () => new Promise((done) => (finish = done)) });
    render(<PurlisOnPathRow />);
    const button = await screen.findByRole("button", INSTALL);
    await userEvent.click(button);
    expect(await screen.findByText("Waiting for macOS…")).toBeVisible();
    await userEvent.click(button);
    expect(sent("install_cli_on_path")).toBe(1);

    finish("On PATH");
    expect(await screen.findByText(LINK)).toBeVisible();
    expect(screen.queryByRole("button", INSTALL)).toBeNull();
  });

  it("says the wait and where it ends up in one live region, and keeps the keyboard there", async () => {
    let finish: (said: string) => void = () => undefined;
    machine({ install: () => new Promise((done) => (finish = done)) });
    render(<PurlisOnPathRow />);
    await userEvent.click(await screen.findByRole("button", INSTALL));
    const live = screen.getByRole("status");
    await waitFor(() => expect(live).toHaveTextContent("Waiting for macOS…"));
    finish("On PATH");
    await waitFor(() => expect(live).toHaveTextContent(`On your PATH, at ${LINK}.`));
    await waitFor(() => expect(live).toHaveFocus());
  });

  it("keeps the keyboard in the Notice once its install button goes", async () => {
    machine();
    render(<PurlisOnPathNotice />);
    await userEvent.click(await screen.findByRole("button", INSTALL));
    await waitFor(() => expect(screen.getByRole("button", { name: "Dismiss" })).toHaveFocus());
  });

  it("says the dialog was closed, and offers the button again", async () => {
    machine({ install: () => Promise.reject(CLOSED) });
    render(<PurlisOnPathRow />);
    await userEvent.click(await screen.findByRole("button", INSTALL));
    expect(await screen.findByText(`${CLOSED} Press the button to try again.`)).toBeVisible();
    expect(screen.getByRole("button", INSTALL)).toBeVisible();
  });

  it("is this machine's once, so Notices never says it again", async () => {
    const sent = machine();
    render(<PurlisOnPathRow />);
    await waitFor(() => expect(sent("see_on_this_machine")).toBe(1));
    render(<PurlisOnPathNotice />);
    await waitFor(() => expect(sent("onboarding_progress")).toBe(1));
    expect(screen.queryByText(/Your terminal does not find/)).toBeNull();
  });
});

describe("the Notices entry", () => {
  it("is said on a machine already set up, and kept as seen by Dismiss", async () => {
    const sent = machine();
    render(<PurlisOnPathNotice />);
    expect(await screen.findByText(/Your terminal does not find the/)).toBeVisible();
    expect(sent("install_cli_on_path")).toBe(0);
    await userEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    await waitFor(() => expect(sent("see_on_this_machine")).toBe(1));
    expect(screen.queryByText(/Your terminal does not find the/)).toBeNull();
  });

  it("is said on a machine set up before the guided steps were", async () => {
    machine({ place: null, recents: 1 });
    render(<PurlisOnPathNotice />);
    expect(await screen.findByText(/Your terminal does not find the/)).toBeVisible();
  });

  it.each([
    ["a fresh machine", { place: null }],
    [
      "a first run quit half way",
      { place: { ...DONE, step: "harness" as const, finished_once: false }, recents: 1 },
    ],
  ])("is not said on %s, whose first run says it", async (_, given) => {
    const sent = machine(given);
    render(<PurlisOnPathNotice />);
    await waitFor(() => expect(sent("recent_planes")).toBe(1));
    await new Promise((soon) => setTimeout(soon, 20));
    expect(sent("cli_on_path")).toBe(0);
    expect(screen.queryByText(/Your terminal does not find/)).toBeNull();
  });

  it("is not said again where another window already dismissed it", async () => {
    const sent = machine({ seen: true });
    render(<PurlisOnPathNotice />);
    await waitFor(() => expect(sent("seen_on_this_machine")).toBe(1));
    expect(screen.queryByText(/Your terminal does not find/)).toBeNull();
  });

  it("is not made by an install from the palette on a machine that has purlis", async () => {
    const sent = machine({ at: { found: LINK, unavailable: null } });
    render(<PurlisOnPathNotice />);
    await waitFor(() => expect(sent("cli_on_path")).toBe(1));
    await installOnPath();
    expect(sent("seen_on_this_machine")).toBe(0);
    expect(screen.queryByText(LINK)).toBeNull();
  });

  it("says where purlis is once its button put it there", async () => {
    machine();
    render(<PurlisOnPathNotice />);
    await userEvent.click(await screen.findByRole("button", INSTALL));
    expect(await screen.findByText(LINK)).toBeVisible();
    expect(screen.queryByRole("button", INSTALL)).toBeNull();
  });
});

describe("Settings › You › This machine", () => {
  const row = () => {
    const setting = thisMachineGroup().settings.find((one) => one.id === "you.machine.path");
    return <LiveRow setting={setting as LiveSetting} />;
  };

  it("keeps the offer, without first run's word about doing it later", async () => {
    machine({ seen: true });
    render(row());
    expect(await screen.findByRole("button", INSTALL)).toBeVisible();
    expect(screen.queryByText(/You can also do this later/)).toBeNull();
  });

  it("says where a terminal finds it, whoever put it there", async () => {
    machine({ at: { found: "/opt/homebrew/bin/purlis", unavailable: null } });
    render(row());
    expect(await screen.findByText("/opt/homebrew/bin/purlis")).toBeVisible();
    expect(screen.queryByRole("button", INSTALL)).toBeNull();
  });

  it("says why the window cannot, in the core's words", async () => {
    machine({ at: { found: null, unavailable: "purlis puts itself on PATH on macOS only." } });
    render(row());
    expect(await screen.findByText("purlis puts itself on PATH on macOS only.")).toBeVisible();
  });
});

it("is a cause the machine keeps", () => {
  expect(NOT_IN_TERMINAL).toBe("purlis-not-in-terminal");
});
