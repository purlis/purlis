// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import App from "./App";
import { forgetThisLaunch } from "./regions";
import { pressTab } from "./ui/dialog/dialog.testkit";
import {
  findStripNamed,
  openTheInbox,
  sayingSomething,
  showNotices,
  stripNamed,
} from "./test-strips";

/** The project the status line names, found by its directory: the line draws the project's
 *  name, and its directory is the item's tooltip (qw357). */
const projectAt = (directory: string) =>
  waitFor(() => {
    const item = document.querySelector<HTMLElement>(
      `[data-testid="status-project"][data-directory="${directory}"]`,
    );
    if (item === null) throw new Error(`the status line names no project at ${directory}`);
    return item;
  });

/** The slow-start line, where it is on screen: the Inbox also says what it lists (#1695). */
const slowStart = () =>
  sayingSomething().filter((one) => one.getAttribute("data-cause") === "slow-start");

// The pane's own terminal is driven by the scenario tests, against the real app. Here it
// stands in for one, so these tests are about the tabs, the splits and what they ask the core.
vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

/** Which chats the window has owed the keyboard, the terminal itself being stubbed above. */
const keyboardGiven = vi.hoisted(() => [] as number[]);
vi.mock("./paneKeyboard", async (original) => {
  const real = await original<typeof import("./paneKeyboard")>();
  return {
    ...real,
    giveKeyboardTo: (plane: string, session: number) => {
      keyboardGiven.push(session);
      real.giveKeyboardTo(plane, session);
    },
  };
});

/** The app as `main.tsx` renders it: in StrictMode, which runs effects and state updates
 *  twice, so anything that opens or ends a session twice shows up here. */
const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

afterEach(() => {
  cleanup();
  clearMocks();
  // An Inbox a test opened is remembered as the side's view: the next test starts without it.
  forgetThisLaunch();
});

/** What the core answers when the sidebar reads the plane. These tests are about the tabs,
 *  the splits and what they ask the core, so it is the smallest plane that draws: one
 *  workspace, nothing in it. `Sidebar.test.tsx` is where the sidebar itself is tested. */
/** What the core answers about a launch that passed the limit, on a system with no known cause. */
const SLOW = { said: "charter took 31 s to start, against a 2 s limit.", relaunch: null };
/** The relaunch it suggests on Linux. */
const RELAUNCH =
  "DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null/charter-started-without-the-session-bus charter";

const SIDEBAR = {
  root: "/home/dev/plane",
  workspaces: [
    {
      name: "alpha",
      path: "/home/dev/plane/workspaces/alpha",
      vision: "Ship it",
      todos: [],
      chats: [],
    },
  ],
  personas: ["steward"],
  persona: "steward",
  unfiled: [],
};

/** What the picker draws. One profile, so picking is one click — which is also the shape
 *  ADR 0022 insists on showing rather than skipping: a one-harness machine still picks. */
const START_OPTIONS = {
  profiles: [
    {
      name: "claude",
      kind: "claude",
      shown: "claude",
      source: "built-in",
      is_default: true,
      approval: null,
    },
  ],
  refused: [],
  personas: ["steward"],
  persona: "steward",
  persona_profiles: {},
  ignore_fix: null,
  declares_none: true,
};

/** Opens a chat the way the operator does now: New chat, then a row, then Start.
 *
 *  New chat fills an empty pane (#5289), so these give it one first, from the strip's `+`,
 *  whose one pane is empty.
 *
 *  A harness starts only once a row is picked (ADR 0022) — the dialog shows even when one
 *  profile is available, because skipping it would bring back the harness nobody picked on
 *  a one-harness machine. Every test that wants a session goes through here, which is also
 *  what keeps that rule from being quietly removed: take the picker out of the path and
 *  every one of these fails.
 */
async function openAChat() {
  await waitFor(() =>
    expect([
      ...screen.queryAllByTestId("pane"),
      ...screen.queryAllByTestId("empty-pane"),
    ]).not.toEqual([]),
  );
  if (screen.queryByTestId("empty-pane") === null)
    await userEvent.click(screen.getByRole("button", { name: "New tab" }));
  const empty = await screen.findByTestId("empty-pane");
  await userEvent.click(within(empty).getByRole("button", { name: "New chat" }));
  await userEvent.click(await screen.findByRole("button", { name: "Start chat" }));
}

/** Splits the pane in front. A split starts a harness too, so it picks as well — there is
 *  no path in this app by which a chat starts on a profile nobody chose. */
async function splitInto(which: "Split right" | "Split down") {
  await userEvent.click(screen.getByRole("button", { name: which }));
  await userEvent.click(await screen.findByRole("button", { name: "Start chat" }));
}

/**
 * Ends a chat the way the operator does now: press, then answer.
 *
 * **Every route to ending one asks first** (`EndingChat.tsx`, the operator's *"closing
 * session should ask confirmation"*) — a tab's `×`, a pane's `×` and the palette's rows all
 * go through one place. So every test that ends a chat comes through here, which is also
 * what keeps the rule from being quietly removed: take the question out and every one of
 * these fails with a chat that ended without being asked about.
 *
 * `name` is the row's own words, which are the dialog's too, so this presses the answer that
 * belongs to the chat under test rather than whichever button happens to be second.
 */
/**
 * Asks to end chat `name` the one way there is (#4753, #4756): End… in its pane's ⋯. A close
 * ends nothing. Answers the question it asks.
 */
async function askToEnd(name: string) {
  await userEvent.click(screen.getAllByRole("button", { name: `More for ${name}` })[0]);
  await userEvent.click(await screen.findByRole("menuitem", { name: "End…" }));
  return screen.findByRole("alertdialog", { name: `End chat ${name}…?` });
}

/** Ends chat `name` by End… and its Close. */
async function endChat(name: string) {
  const asking = await askToEnd(name);
  await userEvent.click(within(asking).getByRole("button", { name: "Close" }));
}

/**
 * The controls in one pane's corner, found by the session that pane is showing.
 *
 * **There is one set per pane now**, which is the operator's whole point: `Split right` and
 * `End this pane's chat` used to be single buttons on the bar acting on whichever pane was
 * focused, and a window split four ways gave no sign of which that was. So a test that says
 * "press Split right" no longer names a target, and this is what names one.
 */
function paneDoing(session: number) {
  const holder = screen.getByText(`session ${session}`).closest(".pane-frame");
  if (!holder) throw new Error(`no pane is showing session ${session}`);
  return within(holder as HTMLElement);
}

/** Answers every command the app sends, and records what it was asked. `options` is what the
 *  picker offers, and `found` what a look at the machine finds (the harness setup tab's look,
 *  FR-29): unanswered unless a test says, as an older core would leave it. */
function core(
  options: unknown = START_OPTIONS,
  found: () => unknown = () => null,
  /** Whether the core's events reach the window, for a test that has the core send one. */
  events = false,
  /** What the core says to an end, when it refuses it. */
  refusesEnd?: string,
): { asked: { cmd: string; args: unknown }[] } {
  const asked: { cmd: string; args: unknown }[] = [];
  let opened = 0;
  mockIPC(
    (cmd, args) => {
      asked.push({ cmd, args });
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      // Read, and nothing to say: the right side opens on the Inbox, which lists them (#1738).
      if (cmd === "alerts_everywhere")
        return [{ plane: "/home/dev/plane", alerts: [], stopped: null }];
      if (cmd === "running_sessions") return [];
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "open_session") return ++opened;
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return options;
      if (cmd === "start_chat") return { session: ++opened };
      if (cmd === "harness_setup_found") return found();
      if (cmd === "close_session" && refusesEnd !== undefined) throw refusesEnd;
      return null;
    },
    { shouldMockEvents: events },
  );
  return { asked };
}

/** Chat `session` as the sidebar lists it, working at the plane root. */
function chatRow(session: number) {
  return {
    session,
    name: String(session),
    cwd: "/home/dev/plane",
    harness: "claude",
    in_front: false,
    resumed: null,
    fresh: null,
    profile: "claude",
    persona: "steward",
    unreported: null,
    guessed: null,
    pinned: false,
    label: null,
    from: null,
  };
}

/** A look at a machine with one harness `installed` (by its word), or none. */
function harnessesHere(installed?: string) {
  const row = (name: string, title: string) => ({
    name,
    title,
    installed: name === installed,
    signed_in: false,
    installer: `install ${name}`,
    installer_page: `https://example.com/${name}`,
  });
  return {
    harnesses: [row("claude", "Claude Code"), row("codex", "Codex"), row("opencode", "opencode")],
    local_models: [],
  };
}

const panes = () => screen.getAllByTestId("pane").map((pane) => pane.textContent);
// Scoped to the tab strip: the sidebar lists workspaces as a tablist too, so a query for
// `role="tab"` across the whole window mixes a workspace in among the tabs.
const tabs = () =>
  within(stripNamed("Tabs"))
    .getAllByRole("tab")
    // The NAME a tab carries, not everything drawn in it: a tab also says what its chat is
    // doing, and these tests are about which tabs exist.
    .map((tab) => tab.querySelector(".tab-name")?.textContent);

describe("App", () => {
  it("shows the plane the core found", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      // Nothing to put back, so no question (charter-app#250) — `[]` is not an answer to it.
      if (cmd === "relaunch_ask") return null;
      return [];
    });

    render(<App />);

    expect(await projectAt("/home/dev/plane")).toBeInTheDocument();
  });

  it("says why there is no project here, in the resolver's own words", async () => {
    // A launch that HAD a directory and found no project in it. The operator asked a
    // question by running charter there, so they get the answer — and they get the welcome's
    // doors under it, because "no plane" used to be the whole of what this window could say.
    mockIPC(() => {
      throw new Error("no charter.toml in /tmp or any directory above it");
    });

    render(<App />);

    const heading = await screen.findByRole("heading", { level: 1 });
    expect(heading).toHaveTextContent("purlis found no project here");
    // The line under its heading says the resolver's words. Every command fails here, so the
    // recent list says it could not be read too (#1719), in its own status.
    expect(heading.nextElementSibling).toHaveTextContent(/no charter.toml in \/tmp/);
    // By its words: the window also keeps an empty status of its own for a note to come (#10262).
    expect(
      await screen.findByText(/could not read the recent projects/, {
        selector: '[role="status"]',
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Open a folder on this machine…" }),
    ).toBeInTheDocument();
  });

  it("does not open with an error when the launch had nothing to go on at all", async () => {
    // A `.app` double-clicked from the dock has `/` for a working directory, so the core
    // opens holding nothing. That is a newcomer's first screen and it must not be an error
    // about a concept they do not have yet — which is exactly what the window used to draw.
    mockIPC((cmd) => {
      if (cmd === "plane_at_launch") return { plane: null, from: null, why: null };
      if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
      return null;
    });

    render(<App />);

    // A machine that remembers no project gets the welcome, as every machine does (#1812).
    expect(await screen.findByRole("heading", { level: 1 })).toHaveTextContent("Welcome to purlis");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("tells the core when its first frame is on screen", async () => {
    // Where cold start ends. The core prints it only when the app was started to be measured.
    const { asked } = core();

    render(<App />);

    await vi.waitFor(() => expect(asked.map((one) => one.cmd)).toContain("first_frame"));
  });

  it("tells the forge poller what it shows as it opens, and again as it gains the focus", async () => {
    // W3b (#735): until a window says, nothing is polled; the window the person is in says last.
    const { asked } = core();
    const told = () =>
      asked
        .filter((one) => one.cmd === "merge_watch_focus")
        .map((one) => (one.args as { focus: unknown }).focus);

    render(<App />);

    expect(await projectAt("/home/dev/plane")).toBeInTheDocument();
    await waitFor(() => expect(told().at(-1)).toBe("workspace"));
    const before = told().length;
    act(() => void fireEvent.focus(window));
    await vi.waitFor(() => expect(told()).toHaveLength(before + 1));
    expect(told().at(-1)).toBe("workspace");
  });

  it("says why a launch took longer than the limit, because nothing else could have", async () => {
    // charter-app#24: on a Linux session whose desktop portal cannot start, the app is not
    // on screen for half a minute with no window and no icon to say why. The core writes a
    // line to standard error while it waits; an operator who clicked an icon never sees it,
    // so the first frame is where they are told.
    mockIPC((cmd) => {
      if (cmd === "first_frame") return SLOW;
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "chats_that_would_not_start") return [];
      return null;
    });

    render(<App />);
    // A project is in front: the window's own lines are listed in its Inbox (#1695).
    await openTheInbox();

    await waitFor(() => expect(slowStart()).toHaveLength(1));
    expect(slowStart()[0]).toHaveTextContent("charter took 31 s to start, against a 2 s limit.");
  });

  it("lists the window's own lines with the opener's, in one list at the top of its page", async () => {
    // D-LB-1: a window with no project has no Inbox, so what it says about itself (a slow
    // start here) stood alone under the title bar, and the opener's own lines (a recent the
    // store would not take back) stood at the foot of its page. Now they are one list, the
    // most important first, at the top of the page the window draws with no project.
    mockIPC((cmd) => {
      if (cmd === "first_frame") return SLOW;
      if (cmd === "plane_at_launch") return { plane: null, from: null, why: null };
      if (cmd === "recent_planes")
        return {
          planes: [{ path: "/home/dev/ops", name: "ops", approved: true }],
          dropped: ["purlis forgot /home/dev/old: its entry was unreadable."],
          gone: [],
          forgetful: null,
        };
      return null;
    });

    render(<App />);

    const heading = await screen.findByRole("heading", { name: "Welcome to purlis" });
    const page = heading.closest(".body");
    if (page === null) throw new Error("the opener is drawn outside the window's body");
    const lists = await waitFor(() => {
      const found = page.querySelectorAll("[data-scope=notice-list]:not([hidden])");
      expect(found).toHaveLength(1);
      expect(found[0].querySelectorAll("[data-cause]")).toHaveLength(2);
      return found;
    });
    expect(
      [...lists[0].querySelectorAll("[data-cause]")].map((one) => one.getAttribute("data-cause")),
    ).toEqual([
      "slow-start",
      "not-remembered:purlis forgot /home/dev/old: its entry was unreadable.",
    ]);
    // Above the page's heading, and nothing of the kind is left over the body.
    expect(
      lists[0].compareDocumentPosition(heading) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(document.querySelectorAll("[data-cause]")).toHaveLength(2);
  });

  it("says nothing about an ordinary launch", async () => {
    // The core answers with nothing when the launch was inside the limit, and a window that
    // drew an empty notice on every start would be noise on every start.
    core(START_OPTIONS, () => null, true);

    render(<App />);

    expect(await projectAt("/home/dev/plane")).toBeInTheDocument();
    // Its chats are back, as the core says of every project it opens (#5322): the rail's
    // "Loading 1 project…" has nothing more to say (#5323).
    await act(() =>
      emit("project-ready", {
        plane: "/home/dev/plane",
        outcome: { kind: "ready", back: 0, wanted: 0 },
      }),
    );
    await waitFor(() => expect(sayingSomething()).toEqual([]));
  });

  it("puts that notice away when it is dismissed", async () => {
    // The launch is over by the time it is read, and the news does not improve.
    mockIPC((cmd) => {
      if (cmd === "first_frame") return SLOW;
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "chats_that_would_not_start") return [];
      return null;
    });
    render(<App />);
    // A project is in front: the window's own lines are listed in its Inbox (#1695).
    await openTheInbox();
    await waitFor(() => expect(slowStart()).toHaveLength(1));

    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

    expect(slowStart()).toEqual([]);
  });

  it("offers the relaunch it suggests as Copy command", async () => {
    // NO-4: the window has no fix for a launch already made, so the relaunch is copied whole
    // rather than retyped (V91q's last resort, listed as debt by `Notice.guard.test.ts`).
    const user = userEvent.setup();
    mockIPC((cmd) => {
      if (cmd === "first_frame") return { ...SLOW, relaunch: RELAUNCH };
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "chats_that_would_not_start") return [];
      return null;
    });
    render(<App />);
    // A project is in front: the window's own lines are listed in its Inbox (#1695).
    await openTheInbox();
    await waitFor(() => expect(slowStart()).toHaveLength(1));

    await user.click(within(slowStart()[0]).getByRole("button", { name: "Copy command" }));

    expect(await navigator.clipboard.readText()).toBe(RELAUNCH);
  });

  it("offers no Copy command where no relaunch is known", async () => {
    mockIPC((cmd) => {
      if (cmd === "first_frame") return SLOW;
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "chats_that_would_not_start") return [];
      return null;
    });
    render(<App />);
    // A project is in front: the window's own lines are listed in its Inbox (#1695).
    await openTheInbox();
    await waitFor(() => expect(slowStart()).toHaveLength(1));

    expect(within(slowStart()[0]).queryByRole("button", { name: "Copy command" })).toBeNull();
  });

  it("does not send that marker once the window has gone", async () => {
    // It is sent a frame after the window paints, which can be after the window is gone —
    // and then it reaches whatever the next test, or the next window, has put there.
    const { asked } = core();

    const { unmount } = render(<App />);
    unmount();
    await new Promise((done) => setTimeout(done, 100));

    expect(asked.map((one) => one.cmd)).not.toContain("first_frame");
  });

  it("stays usable when the core cannot take that marker", async () => {
    // It is instrumentation: a window whose marker is refused is still a window, and an
    // unhandled rejection is not how it says so.
    mockIPC((cmd) => {
      if (cmd === "first_frame") throw new Error("no");
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      return null;
    });

    render(<App />);

    expect(await projectAt("/home/dev/plane")).toBeInTheDocument();
    // The one empty pane every strip keeps (#4758), where the old empty window was.
    expect(await screen.findByTestId("empty-pane")).toBeInTheDocument();
  });

  // What the window does with sessions the core is already holding is in
  // `lifecycle.test.tsx`: it draws them as tabs. It used to end them, which a relaunch and a
  // reload both now depend on it not doing.

  it("opens a session in the empty tab's pane", async () => {
    const { asked } = core();
    render(<App />);

    await openAChat();

    expect(await screen.findByTestId("pane")).toHaveTextContent("session 1");
    expect(tabs()).toEqual(["steward 1"]);
    // `start_chat` and not `open_session`: a chat now starts on the profile that was
    // picked, and the command that opens a bare shell is not in this path at all.
    const started = asked.find(({ cmd }) => cmd === "start_chat");
    expect(started?.args).toMatchObject({ profile: "claude", persona: "steward" });
  });

  it("splits the pane in front into two, each with its own session", async () => {
    core();
    render(<App />);
    await openAChat();

    await splitInto("Split right");

    expect(panes()).toEqual(["session 1", "session 2"]);
  });

  it("names the handle between split panes for what moving it does (#629)", async () => {
    core();
    render(<App />);
    await openAChat();

    await splitInto("Split right");

    // The same wording as the region handles and the file tree's: a handle is named for
    // what dragging it does, so a screen reader says more than "separator".
    expect(screen.getByRole("separator", { name: "Resize the split" })).toBeInTheDocument();
  });

  describe("on a machine with no harness (FR-29c, #963)", () => {
    /** The setup tab in front, and no picker: every row it would list fails with "not found". */
    async function expectTheSetupTab() {
      const setup = await within(await findStripNamed("Tabs")).findByRole("tab", {
        name: /Set up a harness · /,
      });
      expect(setup).toHaveAttribute("aria-selected", "true");
      expect(screen.queryByRole("dialog", { name: "Start a chat" })).not.toBeInTheDocument();
    }

    it("opens the setup tab from New chat, not a picker that cannot start anything", async () => {
      const { asked } = core(START_OPTIONS, () => harnessesHere());
      render(<App />);

      await userEvent.click(await screen.findByRole("button", { name: "New chat" }));

      await expectTheSetupTab();
      expect(asked.filter(({ cmd }) => cmd === "start_chat")).toEqual([]);
    });

    it("opens the setup tab from the palette's New chat", async () => {
      core(START_OPTIONS, () => harnessesHere());
      render(<App />);
      await screen.findByRole("button", { name: "New chat" });

      await userEvent.keyboard("{F2}");
      await screen.findByRole("dialog", { name: "Command palette" });
      await userEvent.keyboard("New chat{Enter}");

      await expectTheSetupTab();
    });

    it("brings the setup tab forward from a split, and splits nothing", async () => {
      // The harness was there for the first chat, and is gone by the split.
      let installed: string | undefined = "claude";
      core(START_OPTIONS, () => harnessesHere(installed));
      render(<App />);
      await openAChat();
      installed = undefined;

      await userEvent.click(screen.getByRole("button", { name: "Split right" }));

      await expectTheSetupTab();
      // Its tab is in front, so the chat's pane is not drawn; the chat's tab holds one pane.
      await userEvent.click(within(stripNamed("Tabs")).getByRole("tab", { name: /steward 1/ }));
      expect(panes()).toEqual(["session 1"]);
    });

    it("still offers the picker where any harness is installed (ADR 0022)", async () => {
      core(START_OPTIONS, () => harnessesHere("codex"));
      render(<App />);

      await userEvent.click(await screen.findByRole("button", { name: "New chat" }));

      expect(await screen.findByRole("dialog", { name: "Start a chat" })).toBeInTheDocument();
    });

    it("still offers the picker where the project declares a profile of its own", async () => {
      // A profile in `charter.local.toml` names its own command, which the look does not
      // check, so it may start: the picker says for itself whether it does (D-963-1).
      const own = { ...START_OPTIONS.profiles[0], name: "mine", source: "charter.local.toml" };
      core({ ...START_OPTIONS, profiles: [own], declares_none: false }, () => harnessesHere());
      render(<App />);

      await userEvent.click(await screen.findByRole("button", { name: "New chat" }));

      expect(await screen.findByRole("dialog", { name: "Start a chat" })).toBeInTheDocument();
    });
  });

  it("starts a split's chat on the harness picked for it, not the first pane's (HY-13a)", async () => {
    const codex = {
      ...START_OPTIONS.profiles[0],
      name: "codex",
      kind: "codex",
      shown: "codex",
      is_default: false,
    };
    const { asked } = core({ ...START_OPTIONS, profiles: [...START_OPTIONS.profiles, codex] });
    render(<App />);
    await openAChat();

    await userEvent.click(screen.getByRole("button", { name: "Split right" }));
    await userEvent.click(await screen.findByRole("radio", { name: /^codex/ }));
    await userEvent.click(screen.getByRole("button", { name: "Start chat" }));

    await waitFor(() => expect(panes()).toEqual(["session 1", "session 2"]));
    expect(tabs(), "both panes are drawn in the one tab").toHaveLength(1);
    expect(
      asked
        .filter(({ cmd }) => cmd === "start_chat")
        .map(({ args }) => (args as { profile: string }).profile),
    ).toEqual(["claude", "codex"]);
  });

  it("shows only the panes of the tab in front", async () => {
    core();
    render(<App />);
    await openAChat();

    await openAChat();

    expect(tabs()).toEqual(["steward 1", "steward 2"]);
    expect(panes()).toEqual(["session 2"]);
  });

  it("brings a tab back to the front when it is chosen", async () => {
    core();
    render(<App />);
    await openAChat();
    await openAChat();

    await userEvent.click(within(stripNamed("Tabs")).getAllByRole("tab")[0]);

    expect(panes()).toEqual(["session 1"]);
  });

  it("closes a tab and ends none of its chats, asking nothing (#4756)", async () => {
    const { asked } = core();
    render(<App />);
    await openAChat();
    await splitInto("Split right");

    await userEvent.click(screen.getByRole("button", { name: "Close steward 1" }));

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.queryAllByTestId("pane")).toEqual([]);
    // The strip's last tab keeps one empty pane.
    expect(await screen.findByText("Nothing in this pane yet")).toBeInTheDocument();
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toEqual([]);
  });

  it("starts the next chat in the empty tab a close left, not in a tab beside it (#4756)", async () => {
    core();
    render(<App />);
    await openAChat();
    await userEvent.click(screen.getByRole("button", { name: "Close steward 1" }));
    await screen.findByText("Nothing in this pane yet");

    await openAChat();

    expect(tabs()).toEqual(["steward 2"]);
    expect(panes()).toEqual(["session 2"]);
  });

  describe("the head's Close, by how many panes the tab has (#5318)", () => {
    /** The Close of every pane on screen, read off the heads. */
    const closes = () => screen.queryAllByRole("button", { name: "Close this pane" });

    it("is not drawn on a tab's only pane, whose two splits are", async () => {
      core();
      render(<App />);
      await openAChat();

      expect(closes()).toEqual([]);
      expect(paneDoing(1).getByRole("button", { name: "Split right" })).toBeInTheDocument();
      expect(paneDoing(1).getByRole("button", { name: "Split down" })).toBeInTheDocument();
    });

    it("comes on both panes' heads with a second pane, and goes when it is closed again", async () => {
      core();
      render(<App />);
      await openAChat();
      await splitInto("Split right");

      await waitFor(() => expect(closes()).toHaveLength(2));
      expect(paneDoing(1).getByRole("button", { name: "Close this pane" })).toBeInTheDocument();
      expect(paneDoing(2).getByRole("button", { name: "Close this pane" })).toBeInTheDocument();

      await userEvent.click(paneDoing(2).getByRole("button", { name: "Close this pane" }));

      await waitFor(() => expect(panes()).toEqual(["session 1"]));
      expect(closes()).toEqual([]);
    });

    it("leaves the tab's × doing what the Close did on the strip's last tab: one empty pane", async () => {
      core();
      render(<App />);
      await openAChat();

      await userEvent.click(screen.getByRole("button", { name: "Close steward 1" }));

      expect(await screen.findByText("Nothing in this pane yet")).toBeInTheDocument();
      expect(tabs()).toHaveLength(1);
    });

    it("leaves the keyboard in the empty pane the strip's last tab keeps, after the tab's ×", async () => {
      core();
      render(<App />);
      await openAChat();

      await userEvent.click(screen.getByRole("button", { name: "Close steward 1" }));

      const empty = await screen.findByTestId("empty-pane");
      await waitFor(() => expect(empty).toContainElement(document.activeElement as HTMLElement));
    });

    it("puts the keyboard in the tab now in front, after the front tab's ×", async () => {
      core();
      render(<App />);
      await openAChat();
      await openAChat();

      keyboardGiven.length = 0;

      await userEvent.click(screen.getByRole("button", { name: "Close steward 2" }));

      await waitFor(() => expect(panes()).toEqual(["session 1"]));
      expect(keyboardGiven).toEqual([1]);
    });

    it("leaves the keyboard where it was in the front tab, after a background tab's × (#5445)", async () => {
      core();
      render(<App />);
      await openAChat();
      await openAChat();
      await waitFor(() => expect(panes()).toEqual(["session 2"]));
      // The keyboard on something in the front tab: its pane's Split right.
      const where = paneDoing(2).getByRole("button", { name: "Split right" });
      where.focus();
      keyboardGiven.length = 0;

      // Pressed as Chromium presses a button: a mouse down that focuses it unless its default
      // is prevented, then the click. Not `userEvent`'s pointer, which the panels' separators
      // hear across the whole window in jsdom, where every box is at 0,0.
      const x = screen.getByRole("button", { name: "Close steward 1" });
      if (fireEvent.mouseDown(x)) x.focus();
      fireEvent.mouseUp(x);
      fireEvent.click(x);

      await waitFor(() =>
        expect(screen.queryByRole("button", { name: "Close steward 1" })).toBeNull(),
      );
      expect(panes()).toEqual(["session 2"]);
      expect(document.activeElement).toBe(where);
      expect(keyboardGiven).toEqual([]);
    });

    it("is not on an empty pane alone in its tab, whose two splits are", async () => {
      core();
      render(<App />);
      const empty = await screen.findByTestId("empty-pane");
      const frame = within(empty.closest(".pane-frame") as HTMLElement);

      expect(frame.getByRole("button", { name: "Split right" })).toBeInTheDocument();
      expect(frame.queryByRole("button", { name: "Close this pane" })).toBeNull();
    });
  });

  it("clears a pane on Close pane, and its chat goes on (#4756)", async () => {
    const { asked } = core();
    render(<App />);
    await openAChat();
    await splitInto("Split down");

    await userEvent.click(paneDoing(2).getByRole("button", { name: "Close this pane" }));

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(panes()).toEqual(["session 1"]);
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toEqual([]);
  });

  it("puts a closed pane back on the window's Undo, its chat still running (#4763)", async () => {
    core();
    render(<App />);
    await openAChat();
    await splitInto("Split down");

    await userEvent.click(paneDoing(2).getByRole("button", { name: "Close this pane" }));
    expect(await screen.findByText("Closed the pane.")).toBeInTheDocument();
    // Its Undo is a result, listed in Notices since #5645.
    await showNotices();
    await userEvent.click(screen.getByRole("button", { name: "Undo" }));

    await waitFor(() => expect(panes()).toEqual(["session 1", "session 2"]));
  });

  it("puts a closed tab back on the window's Undo, as it was (#4763)", async () => {
    core();
    render(<App />);
    await openAChat();
    await splitInto("Split right");

    await userEvent.click(screen.getByRole("button", { name: "Close steward 1" }));
    expect(await screen.findByText("Closed steward 1.")).toBeInTheDocument();
    // Its Undo is a result, listed in Notices since #5645.
    await showNotices();
    await userEvent.click(screen.getByRole("button", { name: "Undo" }));

    await waitFor(() => expect(panes()).toEqual(["session 1", "session 2"]));
    expect(tabs()).toEqual(["steward 1"]);
  });

  it("closes the pane the button is ON, not the focused one", async () => {
    // **The operator's reason for moving these onto the panes**, as a test: *"this will be
    // clear for spliting — user will know what pane is spliting."* A split leaves the NEW
    // pane focused, so pressing the older pane's own `×` is precisely the case a bar button
    // gets wrong — it would close session 2's pane and leave the pane the operator aimed at.
    const { asked } = core();
    render(<App />);
    await openAChat();
    await splitInto("Split right");

    await userEvent.click(paneDoing(1).getByRole("button", { name: "Close this pane" }));

    expect(panes()).toEqual(["session 2"]);
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toEqual([]);
  });

  it("ends a chat only by End…, which ends its program and leaves its pane on the ended band (#4753, #5019)", async () => {
    const { asked } = core();
    render(<App />);
    await openAChat();

    await endChat("steward 1");

    expect(await screen.findByRole("status", { name: /ended/i })).toBeInTheDocument();
    expect(panes()).toEqual(["session 1"]);
    // The plane travels with the session, because a session number alone names a chat in
    // every plane the process holds.
    expect(asked.filter(({ cmd }) => cmd === "close_session").map(({ args }) => args)).toEqual([
      { plane: "/home/dev/plane", session: 1 },
    ]);
  });

  it("says in End…'s dialog why the core refused, and the pane does not say it ended (#10931)", async () => {
    const why = "purlis could not end chat 1: its session host does not answer.";
    const { asked } = core(START_OPTIONS, () => null, false, why);
    render(<App />);
    await openAChat();

    const asking = await askToEnd("steward 1");
    await userEvent.click(within(asking).getByRole("button", { name: "Close" }));

    expect(await within(asking).findByRole("alert")).toHaveTextContent(why);
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toHaveLength(1);
    await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.queryByRole("status", { name: /ended/i })).toBeNull();
    expect(panes()).toEqual(["session 1"]);
  });

  it("splits the pane the button is ON, not the focused one", async () => {
    // The same rule for the other two controls. After one split the second pane is focused;
    // splitting from the FIRST pane's button has to divide the first pane, which is what an
    // operator aiming at it means and what the bar's button could not express.
    core();
    render(<App />);
    await openAChat();
    await splitInto("Split right");

    await userEvent.click(paneDoing(1).getByRole("button", { name: "Split down" }));
    await userEvent.click(await screen.findByRole("button", { name: "Start chat" }));

    // Session 3 is beside session 1 and not beside session 2: the pane that was pressed is
    // the one that divided. Read off the DOM order, which is the layout's own order.
    expect(panes()).toEqual(["session 1", "session 3", "session 2"]);
  });

  it("asks before it ends a chat, and ends nothing if the answer is no", async () => {
    // The operator's *"closing session should ask confirmation"*. The half worth testing is
    // the cancel: a dialog that ends the chat whichever button is pressed is worse than no
    // dialog, because it teaches the operator that the question is a formality.
    const { asked } = core();
    render(<App />);
    await openAChat();

    const asking = await askToEnd("steward 1");
    await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));

    expect(panes()).toEqual(["session 1"]);
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toEqual([]);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("asks with three answers, Cancel first and focused, and the dialog's own Shift+Tab goes round to Close", async () => {
    // **The order, and the family's wrap round the first edge** (#6069).
    //
    // Until charter-app#186 this was a test about reachability, when the dialogs were Radix's:
    // its `FocusScope` handled Tab only at the scope's two edges, so the confirm was reachable
    // by Shift+Tab from Cancel exactly while these were the only two tabbables. That is gone.
    //
    // What it pins now is the ORDER, which matters for a reason of its own: **Cancel is first
    // and focused, so a Return pressed by reflex cancels rather than ends a chat.** And that
    // Shift+Tab from that first stop is the dialog family's (`useTabbing` and `tabOrder.ts` in
    // `ui/dialog`), round to the last stop that can be pressed, and not React Aria's own
    // `FocusScope`, which wraps round the dialog as well and would pass a test that only watched
    // the focus (`pressTab`). `Modals.keyboard.test.tsx` walks every modal in the window.
    core();
    render(<App />);
    await openAChat();

    const asking = await askToEnd("steward 1");

    // Read off the DOM rather than asked for by name: "these three, in this order" is the
    // claim, and `getByRole` for each would pass with a fourth between them. Smart close is
    // last (ADR 0064); this core says nothing about it, so it cannot be pressed.
    const answers = within(asking).getAllByRole("button");
    expect(answers.map((answer) => answer.textContent)).toEqual(["Cancel", "Close", "Smart close"]);
    expect(answers[2]).toBeDisabled();
    // Cancel first, so a Return pressed by reflex cancels. The dialog itself is not in the
    // sequence — React Aria's `Dialog` gives it `tabIndex={-1}`, which the family's tab order
    // passes over.
    expect(answers[0]).toHaveFocus();

    pressTab(true);

    await waitFor(() => expect(answers[1]).toHaveFocus());
  });

  it("ends the chat when the confirm is pressed by the keyboard alone", async () => {
    // **This is the claim `palette.e2e.ts` used to carry, tested where it can be evaluated.**
    //
    // The scenario cannot press it. Measured in charter-app#176 with a keydown trace in the
    // real WebView: the engine delivers the key TO the focused button, unprevented —
    // `Enter on <button> "Cancel"` — and does not activate it. Synthesised WebDriver key
    // events carry no implicit activation, so no key a scenario can send will ever press a
    // button. jsdom does implement activation, which makes this the only place the claim can
    // be put to the test at all.
    //
    // A reader who wants the other half — that the question is reachable and answerable by
    // keyboard in the first place — wants the test above: `Cancel` focused, the confirm one
    // Shift+Tab away, nothing in between.
    const { asked } = core();
    render(<App />);
    await openAChat();

    const asking = await askToEnd("steward 1");
    // To Close and no further, by Shift+Tab from the first stop, which the dialog family takes
    // round to the last: Smart close, the last answer, cannot be pressed on a chat this core
    // says nothing about, so it is no stop.
    pressTab(true);
    await waitFor(() =>
      expect(within(asking).getByRole("button", { name: "Close" })).toHaveFocus(),
    );

    await userEvent.keyboard("{Enter}");

    expect(screen.queryByRole("alertdialog")).toBeNull();
    // Its pane stays, under the ended band (#5019).
    expect(await screen.findByRole("status", { name: /ended/i })).toBeInTheDocument();
    expect(asked.filter(({ cmd }) => cmd === "close_session").map(({ args }) => args)).toEqual([
      { plane: "/home/dev/plane", session: 1 },
    ]);
  });

  it("answers the question with Escape, and Escape means no", async () => {
    // `docs/ui-primitives.md`'s rule for every modal in this window: Escape answers, with the
    // NON-destructive answer. It matters most on this one, because this is the only modal
    // that appears without being asked for — a keyboard user's reflex must not end a chat.
    const { asked } = core();
    render(<App />);
    await openAChat();

    await askToEnd("steward 1");
    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(panes()).toEqual(["session 1"]);
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toEqual([]);
  });

  it("gives each chat started from a + tab's empty pane that tab, three in a row (#4758)", async () => {
    // As the scenario plane is: the window is on alpha's strip, while each chat starts where
    // the explorer's pick says, the plane root, and the sidebar read again files it there.
    const started: { session: number; name: string }[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar")
        return {
          ...SIDEBAR,
          unfiled: started.map(({ session, name }) => ({ ...chatRow(session), name })),
        };
      if (cmd === "running_sessions") return started.map(({ session }) => session);
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
      if (cmd === "start_chat") {
        const session = started.length + 1;
        started.push({ session, name: (args as { name: string }).name });
        return { session };
      }
      return null;
    });
    render(<App />);

    for (let one = 0; one < 3; one++) {
      await userEvent.click(await screen.findByRole("button", { name: "New tab" }));
      await openAChat();
      await waitFor(() => expect(panes()).toEqual([`session ${one + 1}`]));
    }

    expect(tabs().filter((name) => name?.startsWith("steward"))).toEqual([
      "steward 1",
      "steward 2",
      "steward 3",
    ]);
  });

  it("starts a chat in the pane New chat was pressed in, though another tab is in front by then (#4758)", async () => {
    // Starting is a round trip, and the person can go to another tab before it answers: the
    // chat still takes the pane it was asked for in, not whichever is in front then.
    let letItStart = () => {};
    let opened = 0;
    mockIPC(async (cmd) => {
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "running_sessions") return [];
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
      if (cmd !== "start_chat") return null;
      if (++opened === 1) return { session: 1 };
      await new Promise<void>((starts) => (letItStart = starts));
      return { session: 2 };
    });
    render(<App />);
    await openAChat();
    await waitFor(() => expect(panes()).toEqual(["session 1"]));

    await userEvent.click(screen.getByRole("button", { name: "New tab" }));
    await openAChat();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(stripNamed("Tabs")).getAllByRole("tab")[0]);
    await waitFor(() => expect(panes()).toEqual(["session 1"]));
    letItStart();

    await waitFor(() => expect(tabs()).toEqual(["steward 1", "steward 2"]));
    // And it comes to the front there, as a chat the person started always has.
    expect(panes()).toEqual(["session 2"]);
  });

  it("keeps every chat's tab when + opens another (#4758)", async () => {
    core();
    render(<App />);
    await openAChat();
    await userEvent.click(screen.getByRole("button", { name: "New tab" }));
    await openAChat();
    await waitFor(() => expect(tabs()).toEqual(["steward 1", "steward 2"]));

    await userEvent.click(screen.getByRole("button", { name: "New tab" }));

    await waitFor(() => expect(tabs()).toEqual(["steward 1", "steward 2", "Empty tab"]));
  });

  it("draws its empty pane when the plane's sidebar cannot be read (#4758)", async () => {
    mockIPC((cmd) => {
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") throw new Error("the plane could not be read");
      if (cmd === "running_sessions") return [];
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      return null;
    });
    render(<App />);

    expect(await screen.findByTestId("empty-pane")).toBeInTheDocument();
  });

  it("keeps a chat it opened for a split whose tab went while it was starting (#4756)", async () => {
    // Starting a session is a real round trip: the tab can be gone by the time it answers. The
    // chat the person started goes on in the sidebar: nothing that takes a pane away ends one.
    const asked: { cmd: string; args: unknown }[] = [];
    let letTheSecondSessionStart = () => {};
    let opened = 0;
    mockIPC(async (cmd, args) => {
      asked.push({ cmd, args });
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "running_sessions") return [];
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
      if (cmd !== "start_chat") return null;
      if (++opened === 1) return { session: 1 };
      await new Promise<void>((starts) => (letTheSecondSessionStart = starts));
      return { session: 2 };
    });
    render(<App />);
    await openAChat();

    await splitInto("Split right");
    // The picker is still up while the split's harness starts, and it is modal: the tab strip
    // behind it is inert and out of the accessibility tree, so an operator reaches the tab's
    // `×` the only way there is — by leaving the picker first. Escape does not call the start
    // back; it is already in flight, which is exactly the race this test is about.
    await userEvent.keyboard("{Escape}");
    // The tab goes by its close, which ends nothing (#4756). End… would leave the chat's pane on
    // the ended band, and the tab with it (#5019).
    await userEvent.click(screen.getByRole("button", { name: "Close steward 1" }));
    letTheSecondSessionStart();

    await waitFor(() => expect(opened).toBe(2));
    // Neither chat is ended: the one the split started goes on in the sidebar.
    expect(asked.filter(({ cmd }) => cmd === "close_session")).toEqual([]);
  });

  it("says why a chat would not start, in the picker, and opens no tab", async () => {
    // Beside the rows and not behind them: the operator is still choosing, and a refusal
    // they cannot see next to what they picked is one they cannot act on. Every refusal a
    // launch has arrives this way — an unwired profile, a kind v1 does not start, a file
    // git would carry.
    mockIPC((cmd) => {
      if (cmd === "plane_at_launch")
        return { plane: "/home/dev/plane", from: "/home/dev/plane", why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "running_sessions") return [];
      if (cmd === "opened_chats") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
      // The panels ask the core too, and this test is about the picker: a refusal from them
      // is a second alert, which is not the one being asserted on.
      if (cmd === "workspace_panels" || cmd === "workspace_repos") return null;
      throw new Error("profile 'work' is new, and nobody has approved it — nothing was started.");
    });
    render(<App />);

    await openAChat();

    expect(await screen.findByRole("alert")).toHaveTextContent("nobody has approved it");
    expect(screen.queryAllByTestId("pane")).toEqual([]);
    // Still open, so the operator can pick another row without starting over.
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
