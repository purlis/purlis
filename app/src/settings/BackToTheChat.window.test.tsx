// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode } from "../railMode";
import { sandboxCommandReturned } from "../sandboxAsked";
import { stripNamed } from "../test-strips";
import { forgetEntering } from "./entering";
import { ALLOWED_LIST, forgetGroups } from "./links";
import { forgetRetries } from "./retry";
import { showSettings, showSettingsLink } from "./show";

/**
 * **Back to the chat, and Try again** (#10002, spec #9987 § Back to the chat): a way into
 * Settings from a chat's own notice, or an Inbox ask about a chat, offers "Back to ‹chat›" in
 * Settings' head. Back closes Settings and shows the chat, which then offers one press that types
 * "Try again" into its input, never sent; after a change to a group that applies only at a
 * chat's start, the press restarts the chat first.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: function TerminalStandIn({ session }: { session: number }) {
    useEffect(() => undefined, [session]);
    return <div data-testid="pane" tabIndex={-1} aria-label={`chat ${session}`} />;
  },
}));

beforeEach(() => {
  forgetEntering();
  forgetGroups();
  forgetRetries();
});
afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
});

const FILE = (which: "shared" | "local") => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});

/** What the window sent the core with its words: the text typed into a chat, and restarts. */
type Sent = { cmd: string; args: Record<string, unknown> };

/** Empty settings files, and every command this file asserts on kept with its words. */
function answers(sent: Sent[]): Answers {
  const keep = (cmd: string, answer: unknown) => (args: Record<string, unknown>) => {
    sent.push({ cmd, args });
    return answer;
  };
  return {
    plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
    project_settings: () => ({ shared: FILE("shared"), local: FILE("local") }),
    save_project_settings: keep("save_project_settings", {
      kind: "saved",
      file: FILE("local"),
    }),
    send_input: keep("send_input", null),
    ask_chat_restart: keep("ask_chat_restart", null),
  };
}

const SHAPE = { projects: 2, chats: 1, workspaces: 1 };
/** A link into a group that asks the core nothing of its own. */
const GENERAL = { group: "project.general" };
/** The first project's one chat, as the test core names it. */
const CHAT = { plane: rootOf(0), chat: 1 };
/** That chat as its tab names it: its persona, then the test core's name for it. */
const CHAT_NAME = "steward steward 1";

const cover = () => screen.queryByRole("region", { name: "Settings" });
const covering = () => {
  const found = cover();
  if (found === null) throw new Error("Settings is not shown");
  return found;
};
const back = () => within(covering()).queryByRole("button", { name: /^Back to / });
const projectTab = (n: number) => {
  const tab = within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label") === nameOf(n));
  if (tab === undefined) throw new Error(`no tab for ${nameOf(n)}`);
  return tab;
};
const projectInFront = () =>
  within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((tab) => tab.getAttribute("aria-selected") === "true")
    ?.getAttribute("aria-label");
/** The words typed into chat `session`, by the bracketed pastes sent it. */
const typedInto = (sent: readonly Sent[], session: number) =>
  sent
    .filter((one) => one.cmd === "send_input" && one.args.session === session)
    .map((one) => one.args.text);

/** The first project's chat, restarted on its conversation in session `session`. */
const restarted = (session: number) => ({
  session,
  id: `${rootOf(0)}#${session}`,
  name: "steward 1",
  cwd: `${rootOf(0)}/workspaces/w0`,
  harness: "claude",
  in_front: true,
  resumed: null,
  fresh: null,
  profile: null,
  persona: "steward",
  unreported: null,
  card: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
});

/** Shows Settings from a notice of the first project's chat. */
async function fromTheChat(asked: Parameters<typeof settled>[0]) {
  act(() => showSettingsLink(GENERAL, rootOf(0), CHAT));
  await settled(asked);
  await waitFor(() => expect(cover()).not.toBeNull());
}

describe("Back to the chat", () => {
  it("shows for a chat's way in and takes the person back to that chat", async () => {
    const sent: Sent[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await fromTheChat(asked);

    const press = await waitFor(() => {
      const found = back();
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(press).toHaveAccessibleName(`Back to ${CHAT_NAME}`);
    await userEvent.click(press);
    await settled(asked);

    expect(cover()).toBeNull();
    expect(projectInFront()).toBe(nameOf(0));
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  }, 60_000);

  it("shows for no way in that names no chat", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    expect(back()).toBeNull();
  }, 60_000);

  it("names the chat's project while Settings shows another, and brings it back", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await fromTheChat(asked);

    fireEvent.click(projectTab(1));
    await settled(asked);
    expect(projectInFront()).toBe(nameOf(1));
    const press = await waitFor(() => {
      const found = back();
      expect(found).toHaveAccessibleName(`Back to ${CHAT_NAME} in ${nameOf(0)}`);
      return found as HTMLElement;
    });

    await userEvent.click(press);
    await settled(asked);
    expect(cover()).toBeNull();
    expect(projectInFront()).toBe(nameOf(0));
  }, 60_000);

  it("goes once the chat has closed", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await fromTheChat(asked);
    fireEvent.click(projectTab(1));
    await settled(asked);
    await waitFor(() => expect(back()).not.toBeNull());

    // Closing a project stays live under Settings, and ends its chats.
    fireEvent.contextMenu(projectTab(0));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Close/ }));
    const asking = await screen.findByRole("alertdialog", { name: /^Close project/ });
    fireEvent.click(within(asking).getByRole("button", { name: /^Close and end/ }));
    await settled(asked);

    await waitFor(() => expect(back()).toBeNull());
    expect(cover()).not.toBeNull();
  }, 60_000);

  it("is never offered for a refusal of the person's own action", async () => {
    // The action-result link names no chat (`followSaid`): the person repeats what they did.
    const { asked } = await aWindow(SHAPE, answers([]));
    act(() => showSettingsLink(GENERAL, rootOf(0)));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    expect(back()).toBeNull();
  }, 60_000);
});

describe("Try again", () => {
  it("types its words into the chat's input, unsent", async () => {
    const sent: Sent[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await fromTheChat(asked);
    await userEvent.click(await waitFor(() => back() as HTMLElement));
    await settled(asked);

    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await settled(asked);

    // One bracketed paste with no Return: the person sends it.
    expect(typedInto(sent, 1)).toEqual(["\x1b[200~Try again\x1b[201~"]);
    expect(sent.some((one) => one.cmd === "ask_chat_restart")).toBe(false);
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  }, 60_000);

  it("offers the restart after a sandbox command returns on a group a chat takes at its start", async () => {
    const sent: Sent[] = [];
    const { asked } = await aWindow(SHAPE, {
      ...answers(sent),
      // The Network page's own reads are not this test's: each says it could not read.
      sandbox_network: () => {
        throw new Error("not read here");
      },
      sandbox_grants: () => [],
      grantable_folders: () => ({ folders: [], dropped: [] }),
    });
    act(() => showSettingsLink(ALLOWED_LIST, rootOf(0), CHAT));
    await settled(asked);
    await waitFor(() => expect(back()).not.toBeNull());

    // Network's Allow, the Allowed list's Remove and Your level's Confirm each say so.
    act(() => sandboxCommandReturned());
    await userEvent.click(back() as HTMLElement);
    await settled(asked);

    expect(screen.getByRole("button", { name: "Restart chat and try again" })).toBeInTheDocument();
  }, 60_000);

  it("restarts the chat first after a change to a group that applies only at its start, then types", async () => {
    const sent: Sent[] = [];
    // The restart is held until the test lets it land, so the run that is ending stays drawn.
    let land = () => {};
    const landed = new Promise<void>((resolve) => {
      land = resolve;
    });
    const core = await aWindow(SHAPE, {
      ...answers(sent),
      restart_chat: async () => {
        await landed;
        return { chat: restarted(9), not_yet: null, notices: [], ask_again: null };
      },
    });
    const waits = (session: number, at: number) =>
      core.chatMoved({
        plane: rootOf(0),
        session,
        state: "waiting",
        needs_you: false,
        queue: [],
        sequence: at,
        moved_at: at,
        reports: [],
      });
    // The chat waits for the person, as a chat whose action was refused does.
    waits(1, 1_000);
    await fromTheChat(core.asked);
    // Harness & profiles applies from a chat's next start ("The harness a chat starts on").
    act(() => showSettingsLink({ group: "project.harness" }, rootOf(0), CHAT));
    await settled(core.asked);
    const env = await within(covering()).findByRole("textbox", {
      name: "Environment passed to chats",
    });
    await userEvent.type(env, "AWS_PROFILE");
    act(() => env.blur());
    await settled(core.asked);
    await waitFor(() => expect(sent.some((one) => one.cmd === "save_project_settings")).toBe(true));

    await userEvent.click(back() as HTMLElement);
    await settled(core.asked);
    const press = screen.getByRole("button", { name: "Restart chat and try again" });
    await userEvent.click(press);
    await settled(core.asked);

    expect(sent.filter((one) => one.cmd === "ask_chat_restart").map((one) => one.args)).toEqual([
      { plane: rootOf(0), session: 1 },
    ]);
    // Nothing is typed into the run that is ending, though it waits for the person, and the
    // words go to the new one once it does.
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    expect(typedInto(sent, 1)).toEqual([]);
    land();
    await settled(core.asked);
    expect(typedInto(sent, 1)).toEqual([]);
    waits(9, 2_000);
    await settled(core.asked);
    await waitFor(() => expect(typedInto(sent, 9)).toEqual(["\x1b[200~Try again\x1b[201~"]));
  }, 60_000);
});
