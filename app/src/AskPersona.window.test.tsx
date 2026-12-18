// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { GRIP_HANDLE } from "./paneDrag";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { chatList, openSubmenus, pressMenuPath } from "./menus.testkit";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import App from "./App";
import { askOfDispatch, askOfVault } from "./test-asks";
import type { AskOffer, AskPlace, AskPlaces, DispatchPending, VaultRefused } from "./bindings";
import { forgetDismissals } from "./dismissals";
import { aTabForEachChat } from "./laidOut.testkit";
import { stripNamed } from "./test-strips";
import { forgetInboxOpen, inboxAwayAtLaunch } from "./test-inbox";
import { pickIn } from "./ui/select/select.testkit";

/**
 * **Ask {persona}…, from a chat's tab**, against the whole window: the row on the tab's menu,
 * the dialog it opens, the one command its answer sends (`ask_persona_chat`), and the row's
 * absence where an administrator's policy locks all dispatch.
 *
 * The pane stands in for a chat's own pane and carries one button, which opens the dialog the
 * way a Notice on that pane does (`useAskPersona`).
 */

vi.mock("./SessionPane", async () => {
  const { useAskPersona } = await import("./AskPersona");
  return {
    SessionPane: ({ session }: { session: number }) => {
      const ask = useAskPersona();
      return (
        <div data-testid="pane">
          session {session}
          <button
            onClick={() =>
              ask(session, "devops", {
                name: "use vault prod",
                ask: "Run the check that needs vault prod.",
              })
            }
          >
            A Notice names devops
          </button>
        </div>
      );
    },
  };
});

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

// A pane's Notice is listed in the Inbox too, and the right side opens on it since #1738: these
// tests are about the pane's, so the side opens on another view.
beforeEach(inboxAwayAtLaunch);
afterEach(forgetInboxOpen);
afterEach(() => {
  cleanup();
  clearMocks();
  forgetDismissals();
});

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;

const CHAT = {
  session: 4,
  name: "4",
  cwd: ALPHA,
  harness: "claude",
  in_front: true,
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

const OPEN: AskOffer = { personas: ["devops", "steward"], locked: null, locked_for: [] };
const LOCKED =
  "No chat is dispatched to a persona in this project. Locked by policy, set by root in /etc/purlis/policy.toml.";

type Core = {
  offer: AskOffer;
  refused?: string;
  /** The vaults the steward chat was refused. */
  refusals?: VaultRefused[];
  /** What the steward chat asked of other personas, held for the person. */
  dispatches?: DispatchPending[];
  /** Where the task could work, as the core says it (`ask_places`), or says each time. */
  places?: AskPlaces | (() => AskPlaces | Promise<AskPlaces>);
  /** The core's sentence for the tasks already working at each place, by its word. */
  shared?: Record<string, string>;
  /** Its answer to `ask_persona_chat`, where a test holds it until it says. */
  answer?: () => Promise<number>;
};

/** A chat that works in its workspace's one repo, asking a persona with no default of its own. */
const place = (workspace: string | null, over: Partial<AskPlace> = {}): AskPlace => ({
  workspace,
  refused: null,
  branch: { repos: ["api"], stands_in: null, refused: null },
  pool: null,
  pool_refused: null,
  no_pool: null,
  ...over,
});
const HERE = place("alpha", { branch: { repos: ["api"], stands_in: "api", refused: null } });
const IN_A_REPO: AskPlaces = {
  isolates: false,
  here: HERE,
  workspaces: [place("beta")],
  pools: [],
  asker_on: null,
};
const POOLS = ["ci", "gpu"].map((pool) => ({ pool, offered: true, said: null }));

/** The core's sentence for a chat that works in no repo. */
const NO_REPO =
  "That chat works in no repo, so there is none to cut a branch of its own from. Choose that chat's folder, or ask from a chat that works in a repo.";

/** Vault devops, refused to the steward chat: it is tagged for devops. */
const REFUSED: VaultRefused = {
  plane: PLANE,
  session: 4,
  vault: "devops",
  persona: "steward",
  tagged_for: "devops",
  dispatch_to: "devops",
  locked: null,
};

/** The steward chat's own dispatch to devops, held for the person's answer. */
const HELD: DispatchPending = {
  plane: PLANE,
  id: 3,
  session: 4,
  chat: "4",
  asking: "steward",
  target: "devops",
  brief: "# Verify the release on prod\n\nRead-only.",
  brief_cut: false,
  brief_lines: 3,
  levels: ["chat", "you", "project"],
  locked: null,
  never_unread: null,
  works_in: null,
  works_in_missing: false,
  allowed_in: [],
  works_with: "devops works with its own access: no vault; no hosts beyond the project's.",
  also: [],
  shown: "s0",
  task: null,
  task_cut: false,
  profile: null,
  mode: "task",
  runs_on: null,
};

function core(now: Core) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC(
    (cmd, args) => {
      asked.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "opened_chats") return [CHAT];
      // A chat has a tab only from the stored layout (#4758): this one is on alpha's strip.
      if (cmd === "reopened_layout") return aTabForEachChat([CHAT], () => "alpha");
      if (cmd === "plane_sidebar")
        return {
          root: PLANE,
          personas: ["devops", "steward"],
          persona: "steward",
          unfiled: [],
          workspaces: [
            { name: "alpha", path: ALPHA, vision: "", todos: [], chats: [CHAT] },
            {
              name: "beta",
              path: `${PLANE}/workspaces/beta`,
              vision: "",
              todos: [],
              chats: [],
            },
          ],
        };
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "ask_persona_offer") return now.offer;
      if (cmd === "vault_refusals") return now.refusals ?? [];
      if (cmd === "dispatch_grants_needed") return now.dispatches ?? [];
      // The asks registry lists each held dispatch, which its Notice draws from (#1695).
      if (cmd === "asks_waiting")
        return {
          plane: PLANE,
          asks: [
            ...(now.dispatches ?? []).map((one) => askOfDispatch(one)),
            // And each vault refused, which its Notice draws from too (#5160).
            ...(now.refusals ?? []).map((one) => askOfVault(one)),
          ],
        };
      if (cmd === "ask_places")
        return typeof now.places === "function" ? now.places() : (now.places ?? IN_A_REPO);
      if (cmd === "task_folder_shared")
        return now.shared?.[(args as { place: string }).place] ?? null;
      if (cmd === "ask_persona_chat") {
        if (now.answer) return now.answer();
        if (now.refused !== undefined) throw new Error(now.refused);
        return 9;
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    asked: (cmd: string) => asked.filter((one) => one.cmd === cmd).map(({ args }) => args),
  };
}

/** What the dialog's footer says beside its buttons. */
const summaryOf = (dialog: HTMLElement) =>
  dialog.querySelector('[data-scope="dialog"][data-part="summary"]')?.textContent ?? "";

async function settled() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

async function aStewardChat(now: Partial<Core> = {}) {
  const said = core({ offer: OPEN, ...now });
  render(<App />);
  await screen.findByTestId("pane");
  await settled();
  return said;
}

/** The steward chat's one list (#4753), as a right-click on its row opens it: the list its
 *  pane's ⋯ and the palette have too. */
async function chatMenu() {
  const strip = stripNamed("Tabs");
  const tab = await waitFor(() => within(strip).getAllByRole("tab")[0]);
  return chatList(tab.querySelector(".tab-name")?.textContent ?? "");
}

/** Ask devops…, opened from the chat's menu, with its boxes written. */
async function askedDevops() {
  await chatMenu();
  await pressMenuPath("Ask", "devops…");
  const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
  await userEvent.type(within(dialog).getByLabelText("Task name"), "check prod");
  await userEvent.type(within(dialog).getByLabelText("What to ask"), "Is prod healthy?");
  return { dialog, send: within(dialog).getByRole("button", { name: /^Ask devops/ }) };
}

describe("Ask a persona from a chat's tab", () => {
  it("offers one row per persona the project has finished, on the tab's menu", async () => {
    await aStewardChat();

    // One *Ask* row on the tab's menu, which opens a row per persona, named by the persona.
    await chatMenu();
    const sub = await openSubmenus("Ask");

    expect(within(sub).getByRole("menuitem", { name: "devops…" })).toBeEnabled();
    expect(within(sub).getByRole("menuitem", { name: "steward…" })).toBeEnabled();
  });

  it("asks for a task name and what to ask, and starts a devops chat under this one that takes no tab", async () => {
    const { asked } = await aStewardChat();

    await chatMenu();
    await pressMenuPath("Ask", "devops…");

    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    const send = within(dialog).getByRole("button", { name: "Ask devops" });
    // Nothing to send yet, so nothing is sent.
    expect(send).toBeDisabled();
    await userEvent.type(within(dialog).getByLabelText("Task name"), "check prod");
    expect(send).toBeDisabled();
    await userEvent.type(within(dialog).getByLabelText("What to ask"), "Is prod healthy?");
    // It says where the report goes and who it is marked as started by.
    expect(dialog).toHaveTextContent(
      "Its report comes back to steward 4, marked as started by you.",
    );
    expect(asked("ask_persona_chat")).toEqual([]);

    await userEvent.click(send);

    await waitFor(() =>
      expect(asked("ask_persona_chat")).toEqual([
        {
          plane: PLANE,
          session: 4,
          persona: "devops",
          name: "check prod",
          ask: "Is prod healthy?",
          // Nothing was picked: this chat's folder, by its word (#9733).
          place: "here",
          runsOn: { picked: null, shown: null },
          columns: 80,
          rows: 24,
        },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Ask devops" })).toBeNull());

    // The core tells the window of the chat it started, as it does for one a chat started. A
    // started task shows in the sidebar only (#4758): the strip keeps the one tab it had, and
    // the chat being read stays in front.
    await act(() =>
      emit("handoff-arrived", {
        plane: PLANE,
        session: 9,
        name: "9",
        label: "check prod",
        from: { name: "steward 4", workspace: "alpha", chat: 4, task: true },
        workspace: "alpha",
        persona: "devops",
        harness: "claude",
      }),
    );
    await settled();
    const tabs = within(stripNamed("Tabs")).getAllByRole("tab");
    expect(tabs).toHaveLength(1);
    expect(tabs[0]).not.toHaveTextContent("check prod");
    expect(tabs[0]).toHaveAttribute("aria-selected", "true");
  });

  it("offers three places to work, and sends the core its one word for the pick", async () => {
    // #1453: this chat's folder, a branch of its own, or another workspace. The window says
    // branch and folder, never worktree (ADR 0072 §4); the core's word for it is `worktree`.
    const { asked } = await aStewardChat();
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    await userEvent.type(within(dialog).getByLabelText("Task name"), "check prod");
    await userEvent.type(within(dialog).getByLabelText("What to ask"), "Is prod healthy?");

    const places = within(dialog).getByRole("radiogroup", { name: "Where it works" });
    // Once the core has said the places: until then none is picked.
    await waitFor(() =>
      expect(
        within(places)
          .getAllByRole("radio")
          .map((radio) => String((radio as HTMLInputElement).checked)),
      ).toEqual(["true", "false", "false"]),
    );
    expect(dialog).not.toHaveTextContent(/worktree/i);

    await userEvent.click(within(places).getByRole("radio", { name: "A branch of its own there" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ask devops" }));

    await waitFor(() =>
      expect(asked("ask_persona_chat")).toEqual([
        {
          plane: PLANE,
          session: 4,
          persona: "devops",
          name: "check prod",
          ask: "Is prod healthy?",
          // The repo it stands in is named, so another in its place is refused.
          place: "worktree:api",
          runsOn: { picked: null, shown: null },
          columns: 80,
          rows: 24,
        },
      ]),
    );
  });

  it("picks the branch for a persona that isolates, and honours this chat's folder instead (#9733)", async () => {
    const { asked } = await aStewardChat({ places: { ...IN_A_REPO, isolates: true } });
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    const places = within(dialog).getByRole("radiogroup", { name: "Where it works" });

    await waitFor(() =>
      expect(
        within(places).getByRole("radio", { name: "A branch of its own there" }),
      ).toBeChecked(),
    );
    expect(places).toHaveAccessibleDescription(
      "devops works on a branch of its own unless you choose otherwise.",
    );
    expect(asked("ask_places")).toContainEqual({ plane: PLANE, session: 4, persona: "devops" });

    await userEvent.type(within(dialog).getByLabelText("Task name"), "check prod");
    await userEvent.type(within(dialog).getByLabelText("What to ask"), "Is prod healthy?");
    await userEvent.click(within(places).getByRole("radio", { name: "This chat's folder" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ask devops" }));

    await waitFor(() =>
      expect(asked("ask_persona_chat").map((args) => args.place)).toEqual(["here"]),
    );
  });

  it("opens on this chat's folder, with why, where an isolating persona can be cut no branch (#9733)", async () => {
    await aStewardChat({
      places: {
        ...IN_A_REPO,
        isolates: true,
        here: place("alpha", { branch: { repos: [], stands_in: null, refused: NO_REPO } }),
      },
    });
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    const places = within(dialog).getByRole("radiogroup", { name: "Where it works" });

    await waitFor(() =>
      expect(within(places).getByRole("radio", { name: "This chat's folder" })).toBeChecked(),
    );
    expect(within(places).getByRole("radio", { name: "A branch of its own there" })).toBeDisabled();
    expect(places).toHaveAccessibleDescription(
      "devops works on a branch of its own by default. None can be cut here, so this chat's folder is chosen.",
    );
    expect(places).toHaveTextContent(NO_REPO);
  });

  it("names the tasks already working where it would work, before it starts (#1534)", async () => {
    const LINT =
      "'lint' is already working in workspaces/alpha with no branch of its own. There are no file locks between tasks: a file two of them change cannot be told apart afterwards. To keep them apart, choose a branch of its own for this one.";
    const { asked } = await aStewardChat({ shared: { here: LINT } });
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });

    expect(await within(dialog).findByTestId("ask-folder-shared")).toHaveTextContent(LINT);
    expect(asked("task_folder_shared")).toContainEqual({ plane: PLANE, session: 4, place: "here" });

    // A branch of its own is a folder purlis cuts for it alone: nothing is said, or asked.
    const before = asked("task_folder_shared").length;
    await userEvent.click(within(dialog).getByRole("radio", { name: "A branch of its own there" }));
    await waitFor(() => expect(within(dialog).queryByTestId("ask-folder-shared")).toBeNull());
    expect(asked("task_folder_shared").length).toBe(before);

    // Another workspace where nobody works says nothing either.
    await userEvent.click(within(dialog).getByRole("radio", { name: "Another workspace" }));
    await pickIn(within(dialog).getByLabelText("Workspace"), "beta");
    await waitFor(() =>
      expect(asked("task_folder_shared")).toContainEqual({
        plane: PLANE,
        session: 4,
        place: "workspace:beta",
      }),
    );
    expect(within(dialog).queryByTestId("ask-folder-shared")).toBeNull();
  });

  it("asks which workspace before it sends a chat into another one", async () => {
    const { asked } = await aStewardChat();
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    await userEvent.type(within(dialog).getByLabelText("Task name"), "check prod");
    await userEvent.type(within(dialog).getByLabelText("What to ask"), "Is prod healthy?");
    const send = within(dialog).getByRole("button", { name: "Ask devops" });

    await userEvent.click(within(dialog).getByRole("radio", { name: "Another workspace" }));

    // The pick has a second half, and nothing is sent without it.
    expect(send).toBeDisabled();
    const which = within(dialog).getByLabelText("Workspace");
    expect(which).toHaveAccessibleDescription("Required");
    // The workspace this chat works in is not offered: there, this chat's folder is the pick.
    expect(within(which).queryByRole("option", { name: "alpha" })).toBeNull();
    await pickIn(which, "beta");
    expect(send).toBeEnabled();
    await userEvent.click(send);

    await waitFor(() =>
      expect(asked("ask_persona_chat").map((args) => args.place)).toEqual(["workspace:beta"]),
    );
  });

  it("asks which repo a branch is cut from, only where there are several (#3912)", async () => {
    const { asked } = await aStewardChat({
      places: {
        ...IN_A_REPO,
        here: place("alpha", {
          branch: { repos: ["api", "web"], stands_in: null, refused: null },
        }),
      },
    });
    const { dialog, send } = await askedDevops();
    expect(within(dialog).queryByLabelText("Repo")).toBeNull();

    await userEvent.click(within(dialog).getByRole("radio", { name: "A branch of its own there" }));

    expect(send).toBeDisabled();
    expect(dialog).toHaveTextContent("Choose a repo.");
    // The select says it must be picked, as well as the dialog (#9812).
    // Said once: the select's, after its row's help.
    expect(within(dialog).getByLabelText("Repo")).toHaveAccessibleDescription(
      "Cut from the branch its remote names as the default. Required",
    );
    await pickIn(within(dialog).getByLabelText("Repo"), "web");
    await waitFor(() => expect(send).toBeEnabled());
    await userEvent.click(send);

    await waitFor(() =>
      expect(asked("ask_persona_chat").map((args) => args.place)).toEqual(["worktree:web"]),
    );
  });

  it("gives a task a branch of its own in another workspace, of the repo picked (#9727)", async () => {
    const { asked } = await aStewardChat({
      places: {
        ...IN_A_REPO,
        workspaces: [
          place("beta", { branch: { repos: ["db", "site"], stands_in: null, refused: null } }),
        ],
      },
    });
    const { dialog, send } = await askedDevops();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Another workspace" }));
    expect(dialog).toHaveTextContent("Choose a workspace.");
    await pickIn(within(dialog).getByLabelText("Workspace"), "beta");
    const tick = within(dialog).getByRole("checkbox", { name: "A branch of its own there" });
    expect(tick).not.toBeChecked();
    await waitFor(() => expect(send).toBeEnabled());

    await userEvent.click(tick);

    expect(send).toBeDisabled();
    expect(within(dialog).getByLabelText("Repo in that workspace")).toHaveAccessibleDescription(
      "Required",
    );
    await pickIn(within(dialog).getByLabelText("Repo in that workspace"), "db");
    // A branch is a folder of its own there: nobody else's is asked about.
    expect(asked("task_folder_shared").map((args) => args.place)).not.toContain(
      "workspace:beta:worktree:db",
    );
    await waitFor(() => expect(send).toBeEnabled());
    await userEvent.click(send);

    await waitFor(() =>
      expect(asked("ask_persona_chat").map((args) => args.place)).toEqual([
        "workspace:beta:worktree:db",
      ]),
    );
  });

  it("names the pool a press would run on, and sends the person's pick of it (#9727)", async () => {
    const { asked } = await aStewardChat({
      places: { ...IN_A_REPO, workspaces: [place("beta", { pool: "ci" })], pools: POOLS },
    });
    const { dialog } = await askedDevops();
    const runsOn = () => within(dialog).getByLabelText("Runs on");
    expect(runsOn()).toHaveTextContent("Workspace default (this machine)");

    // The default is the picked workspace's, and the button says what it comes to.
    await userEvent.click(within(dialog).getByRole("radio", { name: "Another workspace" }));
    await pickIn(within(dialog).getByLabelText("Workspace"), "beta");
    await waitFor(() => expect(runsOn()).toHaveTextContent("Workspace default (pool ci)"));
    expect(within(dialog).getByRole("button", { name: "Ask devops on pool ci" })).toBeEnabled();

    await pickIn(runsOn(), "Pool gpu");
    await userEvent.click(
      await within(dialog).findByRole("button", { name: "Ask devops on pool gpu" }),
    );

    await waitFor(() =>
      expect(asked("ask_persona_chat").map(({ place, runsOn }) => ({ place, runsOn }))).toEqual([
        { place: "workspace:beta", runsOn: { picked: { pool: "gpu" }, shown: "ci" } },
      ]),
    );
  });

  it("sends this machine where the workspace's default is a pool and the person says so", async () => {
    const { asked } = await aStewardChat({
      places: { ...IN_A_REPO, here: { ...HERE, pool: "ci" }, pools: POOLS },
    });
    const { dialog } = await askedDevops();
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Ask devops on pool ci" })).toBeEnabled(),
    );

    await pickIn(
      within(dialog).getByLabelText("Runs on"),
      "This machine, whatever the workspace says",
    );
    await userEvent.click(await within(dialog).findByRole("button", { name: "Ask devops" }));

    await waitFor(() =>
      expect(asked("ask_persona_chat").map((args) => args.runsOn)).toEqual([
        { picked: { pool: null }, shown: "ci" },
      ]),
    );
  });

  it("sends nothing where the workspace's pool is gone, and says the core's sentence", async () => {
    const gone = "Workspace alpha runs its chats on pool old: it isn't kept here.";
    await aStewardChat({
      places: { ...IN_A_REPO, here: { ...HERE, pool: "old", pool_refused: gone }, pools: POOLS },
    });
    const { dialog } = await askedDevops();

    await waitFor(() => expect(dialog).toHaveTextContent(gone));
    expect(dialog).toHaveTextContent("Choose where it runs.");
    expect(within(dialog).getByRole("button", { name: "Ask devops on pool old" })).toBeDisabled();
  });

  it("shows no place as picked until the core has said which one the persona's is", async () => {
    await aStewardChat({ places: () => new Promise<AskPlaces>(() => {}) });
    const { dialog, send } = await askedDevops();

    const radios = within(dialog).getAllByRole("radio");
    expect(radios).toHaveLength(3);
    for (const radio of radios) {
      expect(radio).toBeDisabled();
      expect(radio).not.toBeChecked();
    }
    expect(send).toBeDisabled();
  });

  it("names the one repo of another workspace, so a clone in its place is refused", async () => {
    const { asked } = await aStewardChat();
    const { dialog, send } = await askedDevops();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Another workspace" }));
    await pickIn(within(dialog).getByLabelText("Workspace"), "beta");
    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "A branch of its own there" }),
    );
    await waitFor(() => expect(send).toBeEnabled());
    await userEvent.click(send);

    await waitFor(() =>
      expect(asked("ask_persona_chat").map((args) => args.place)).toEqual([
        "workspace:beta:worktree:api",
      ]),
    );
  });

  it("holds the core to the default it showed, and shows the new one once refused", async () => {
    const changed =
      "Where this task would run has changed while you were writing: it is pool ci now, and it was this machine. Nothing was started. Check where it runs, then ask again.";
    let pool: string | null = null;
    const { asked } = await aStewardChat({
      refused: changed,
      places: () => ({ ...IN_A_REPO, here: { ...HERE, pool }, pools: POOLS }),
    });
    const { dialog, send } = await askedDevops();
    await waitFor(() => expect(send).toBeEnabled());

    pool = "ci";
    await userEvent.click(send);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(changed);
    expect(asked("ask_persona_chat").map((args) => args.runsOn)).toEqual([
      { picked: null, shown: null },
    ]);
    expect(
      await within(dialog).findByRole("button", { name: "Ask devops on pool ci" }),
    ).toBeEnabled();
  });

  it("says a default it can't read is not known, never this machine", async () => {
    const unread = "purlis could not read this machine's settings.";
    await aStewardChat({
      places: { ...IN_A_REPO, here: { ...HERE, pool_refused: unread }, pools: POOLS },
    });
    const { dialog, send } = await askedDevops();

    const runsOn = await within(dialog).findByLabelText("Runs on");
    expect(runsOn).toHaveTextContent("Workspace default (not known)");
    expect(dialog).toHaveTextContent(unread);
    expect(send).toBeDisabled();
  });

  it("says whose files are meant for a chat on a pool, under its folder and its branch", async () => {
    await aStewardChat({ places: { ...IN_A_REPO, asker_on: "ci", pools: POOLS } });
    const { dialog } = await askedDevops();

    const places = within(dialog).getByRole("radiogroup", { name: "Where it works" });
    await waitFor(() =>
      expect(places).toHaveTextContent("the folder meant is the one on this machine"),
    );
    expect(places).toHaveTextContent("the repo meant is the one on this machine");
  });

  it("draws no Runs on where this machine keeps no pool", async () => {
    await aStewardChat();
    const { dialog, send } = await askedDevops();
    await waitFor(() => expect(send).toBeEnabled());
    expect(within(dialog).queryByLabelText("Runs on")).toBeNull();
  });

  it("keeps what you typed and says the core's sentence when the chat does not start", async () => {
    const why =
      "this chat already has 6 persona chats running, which is as many as it may have at once. Wait for one to report, then dispatch again.";
    await aStewardChat({ refused: why });
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    await userEvent.type(within(dialog).getByLabelText("Task name"), "check prod");
    await userEvent.type(within(dialog).getByLabelText("What to ask"), "Is prod healthy?");

    await userEvent.click(within(dialog).getByRole("button", { name: "Ask devops" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(why);
    expect(within(dialog).getByLabelText("Task name")).toHaveValue("check prod");
    expect(within(dialog).getByLabelText("What to ask")).toHaveValue("Is prod healthy?");
  });

  it("keeps the keyboard on Ask while the core works and once it refuses, and asks once (#9822)", async () => {
    const why = "Persona 'devops' is still a draft, and a draft persona runs no chat.";
    let refuse: (why: Error) => void = () => {};
    const { asked } = await aStewardChat({
      answer: () =>
        new Promise<number>((_, reject) => {
          refuse = reject;
        }),
    });
    const { dialog, send } = await askedDevops();
    send.focus();
    await userEvent.keyboard("{Enter}");

    // Unavailable while it asks, and not disabled: a disabled button lets go of the focus.
    await waitFor(() => expect(send).toHaveAttribute("aria-disabled", "true"));
    expect(send).toHaveAccessibleName("Asking devops…");
    expect(send).not.toBeDisabled();
    expect(send).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(asked("ask_persona_chat")).toHaveLength(1);
    // Return in a box submits the dialog's form, which reaches Ask's press too: it sends nothing.
    const box = within(dialog).getByLabelText("Task name");
    box.focus();
    await userEvent.keyboard("{Enter}");
    await settled();
    expect(asked("ask_persona_chat")).toHaveLength(1);
    send.focus();

    await act(async () => refuse(new Error(why)));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(why);
    await waitFor(() => expect(send).not.toHaveAttribute("aria-disabled"));
    expect(send).toHaveFocus();
  });

  it("keeps the keyboard on Ask, unavailable with why, when the places cannot be read again after a refusal (#9841)", async () => {
    const why = "Persona 'devops' is still a draft, and a draft persona runs no chat.";
    const unread = "purlis could not read the workspaces.";
    let refusedYet = false;
    let readsSince = 0;
    await aStewardChat({
      answer: () => {
        refusedYet = true;
        return Promise.reject(new Error(why));
      },
      places: () => {
        if (!refusedYet) return IN_A_REPO;
        readsSince += 1;
        throw new Error(unread);
      },
    });
    const { dialog, send } = await askedDevops();
    send.focus();
    await userEvent.keyboard("{Enter}");

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(why);
    await waitFor(() => expect(readsSince).toBeGreaterThan(0));
    await settled();
    // The place it needs is no longer known: Ask cannot be pressed, and still holds the focus.
    await waitFor(() => expect(send).toHaveAttribute("aria-disabled", "true"));
    expect(send).not.toBeDisabled();
    expect(send).toHaveFocus();
    expect(dialog).toHaveTextContent(unread);
  });

  it("keeps the keyboard on Ask, unavailable with why, when the workspace picked is gone after a refusal (#9841)", async () => {
    const why = "Persona 'devops' is still a draft, and a draft persona runs no chat.";
    let refusedYet = false;
    await aStewardChat({
      answer: () => {
        refusedYet = true;
        return Promise.reject(new Error(why));
      },
      places: () => (refusedYet ? { ...IN_A_REPO, workspaces: [] } : IN_A_REPO),
    });
    const { dialog, send } = await askedDevops();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Another workspace" }));
    await pickIn(within(dialog).getByLabelText("Workspace"), "beta");
    send.focus();
    await userEvent.keyboard("{Enter}");

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(why);
    await waitFor(() => expect(send).toHaveAttribute("aria-disabled", "true"));
    expect(send).not.toBeDisabled();
    expect(send).toHaveFocus();
    expect(summaryOf(dialog)).not.toBe("");
  });

  it("says why Ask is unavailable when the name is emptied after a refusal (#9841)", async () => {
    const why = "Persona 'devops' is still a draft, and a draft persona runs no chat.";
    await aStewardChat({ refused: why });
    const { dialog, send } = await askedDevops();
    await userEvent.click(send);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(why);

    await userEvent.clear(within(dialog).getByLabelText("Task name"));

    await waitFor(() => expect(send).toHaveAttribute("aria-disabled", "true"));
    expect(send).not.toBeDisabled();
    expect(summaryOf(dialog)).toBe("Give the task a name.");
  });

  it("starts nothing on Cancel", async () => {
    const { asked } = await aStewardChat();
    await chatMenu();
    await pressMenuPath("Ask", "devops…");
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("dialog", { name: "Ask devops" })).toBeNull();
    expect(asked("ask_persona_chat")).toEqual([]);
  });

  it("opens prefilled from a Notice on the chat's pane, and sends the same command", async () => {
    const { asked } = await aStewardChat();

    await userEvent.click(screen.getByRole("button", { name: "A Notice names devops" }));

    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    expect(within(dialog).getByLabelText("Task name")).toHaveValue("use vault prod");
    expect(within(dialog).getByLabelText("What to ask")).toHaveValue(
      "Run the check that needs vault prod.",
    );
    // The name is given, so the question is where the keyboard starts.
    expect(within(dialog).getByLabelText("What to ask")).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Ask devops" }));
    await waitFor(() =>
      expect(asked("ask_persona_chat")).toEqual([
        {
          plane: PLANE,
          session: 4,
          persona: "devops",
          name: "use vault prod",
          ask: "Run the check that needs vault prod.",
          place: "here",
          runsOn: { picked: null, shown: null },
          columns: 80,
          rows: 24,
        },
      ]),
    );
  });
});

/**
 * **Dispatching is the chat's work, and the pane says so** (#1481). The operator pressed
 * Dispatch to devops… on a refused vault's Notice, met an empty form and asked: *"is
 * dispatching a manual job? why is it not handled by the caller persona?"* The chat had
 * already dispatched; its request, with its Allow buttons, was on the same pane, hidden by a
 * broken layout, under a Notice that offered a second, manual way.
 */
describe("a refused vault, on a pane whose chat has already asked that persona", () => {
  /** The pane's Notices, top to bottom, by their accessible names. */
  const said = () =>
    [
      ...document.querySelectorAll(
        "[data-scope=notice-row][data-part=stack] > [data-scope=notice][data-placement=pane] > [role='status']",
      ),
    ].map((one) => one.getAttribute("aria-label"));

  it("draws the request that waits for an answer first, above what purlis only reports", async () => {
    await aStewardChat({ refusals: [REFUSED], dispatches: [HELD] });
    await screen.findByRole("status", { name: "Vault" });

    expect(said()).toEqual(["Dispatch to devops", "Vault"]);
    // The chat at a glance is the header's one line, and the Notices are not items of it: they
    // are the pane's band, above the header and the terminal, inside the pane (#1647, #3142).
    const head = document.querySelector(".pane-head");
    expect([...(head?.children ?? [])].map((one) => one.className)).toEqual([
      "pane-chips",
      "pane-actions",
    ]);
    // Its grip first on the line, the persona's mark, which picks the pane up (#4764, #5290).
    expect(head?.querySelector(`[${GRIP_HANDLE}]`)?.closest(".pane-persona")).toBe(
      head?.querySelector(".pane-chips > :first-child"),
    );
    const frame = head?.closest(".pane-frame");
    // The notices are never under the terminal: the pane foot there says only facts (#5202).
    expect([...(frame?.children ?? [])].map((one) => one.classList[0])).toEqual([
      "pane-top",
      "pane-body",
      "pane-foot",
    ]);
    expect(
      [...(frame?.firstElementChild?.children ?? [])].map(
        (one) => one.getAttribute("data-scope") ?? one.className,
      ),
      // The header first and the band under it (#4754), so a Notice arriving never moves it.
    ).toEqual(["pane-head", "notice-row"]);
  });

  it("reads the request top to bottom: the sentence, the answers in order, then the brief", async () => {
    await aStewardChat({ refusals: [REFUSED], dispatches: [HELD] });

    const request = await screen.findByRole("status", { name: "Dispatch to devops" });
    expect(within(request).getByText(/wants to dispatch to devops\./)).toBeTruthy();
    expect(
      within(request)
        .getAllByRole("button")
        .map((one) => one.getAttribute("aria-label") ?? one.textContent),
    ).toEqual([
      "Allow for this chat",
      "Allow for me on this machine, in any workspace",
      "Allow for everyone in this project, in any workspace",
      "Keep blocked",
      "Never for this pair",
      "Close",
    ]);
    // The brief is under the answers, in the same box, in a box of its own that scrolls.
    const brief = screen.getByRole("region", { name: "Brief from the chat" });
    expect(request.nextElementSibling).toContainElement(brief);
    expect(request.nextElementSibling).toHaveAttribute("data-part", "under");
    expect(brief.querySelector("pre")).toHaveClass("block-report-draft", "block-report-brief");
    expect(brief.querySelector("pre")).toHaveTextContent("# Verify the release on prod");
  });

  it("says a held handoff on the pane as a handoff (#1471)", async () => {
    await aStewardChat({ dispatches: [{ ...HELD, mode: "handoff" }] });

    const request = await screen.findByRole("status", { name: "Hand off to devops" });
    expect(request.querySelector('[data-part="message"]')?.textContent).toMatch(
      /This chat runs as steward and wants to hand off to devops\./,
    );
    expect(screen.queryByRole("status", { name: "Dispatch to devops" })).toBeNull();
  });

  it("points the vault's Notice at that request, and offers no manual dispatch beside it", async () => {
    const { asked } = await aStewardChat({ refusals: [REFUSED], dispatches: [HELD] });

    const vault = await screen.findByRole("status", { name: "Vault" });
    await within(vault).findByRole("button", { name: "Show the request" });
    expect(vault).toHaveTextContent("This chat has already asked devops: answer that above.");
    expect(within(vault).queryByRole("button", { name: /^Dispatch to/ })).toBeNull();

    await userEvent.click(within(vault).getByRole("button", { name: "Show the request" }));

    // On the request's line, and no dialog: nothing is asked a second time, and nothing starts.
    expect(screen.getByRole("status", { name: "Dispatch to devops" })).toHaveFocus();
    expect(screen.queryByRole("dialog", { name: "Ask devops" })).toBeNull();
    expect(asked("allow_dispatch")).toEqual([]);
    expect(asked("ask_persona_chat")).toEqual([]);
  });
});

describe("a refused vault, on a pane whose chat has not asked", () => {
  it("opens Ask devops empty, and the dialog says why it is empty", async () => {
    await aStewardChat({ refusals: [REFUSED] });

    const vault = await screen.findByRole("status", { name: "Vault" });
    await userEvent.click(within(vault).getByRole("button", { name: "Dispatch to devops…" }));

    // Nothing a chat produced is typed for the person (the vault's name, the refused command).
    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    expect(within(dialog).getByLabelText("Task name")).toHaveValue("");
    expect(within(dialog).getByLabelText("What to ask")).toHaveValue("");
    expect(dialog).toHaveTextContent(
      "Write the request yourself: the chat's own words are not copied here.",
    );
    expect(dialog).toHaveClass("ask-persona");
  });

  it("does not say so when you open it yourself, from the tab's menu", async () => {
    await aStewardChat();

    await chatMenu();
    await pressMenuPath("Ask", "devops…");

    const dialog = await screen.findByRole("dialog", { name: "Ask devops" });
    expect(dialog).not.toHaveTextContent("Write the request yourself");
  });
});

describe("where policy locks all dispatch", () => {
  it("has no Ask row on the tab's menu, and the palette says why", async () => {
    await aStewardChat({ offer: { personas: [], locked: LOCKED, locked_for: [] } });

    const menu = await chatMenu();
    expect(within(menu).queryByRole("menuitem", { name: "Ask" })).toBeNull();
    await userEvent.keyboard("{Escape}");

    await userEvent.keyboard("{F2}");
    await userEvent.type(screen.getByRole("combobox"), "Ask a persona");
    const row = await screen.findByRole("option", { name: /Ask a persona…/ });
    expect(row).toHaveTextContent(LOCKED);
    expect(row).toHaveAttribute("aria-disabled", "true");
  });

  it("takes a locked pair off this chat's tab, and the palette's row says who locked it", async () => {
    const why =
      "Policy forbids steward chats dispatching to devops. Locked by policy, set by the platform team in /etc/purlis/policy.json.";
    await aStewardChat({
      offer: { ...OPEN, locked_for: [{ session: 4, persona: "devops", why }] },
    });

    await chatMenu();
    const sub = await openSubmenus("Ask");
    expect(within(sub).queryByRole("menuitem", { name: "devops…" })).toBeNull();
    expect(within(sub).getByRole("menuitem", { name: "steward…" })).toBeEnabled();
    await userEvent.keyboard("{Escape}");

    await userEvent.keyboard("{F2}");
    await userEvent.type(screen.getByRole("combobox"), "Ask devops");
    const row = await screen.findByRole("option", { name: /^Ask devops from .*…/ });
    expect(row).toHaveTextContent(why);
    expect(row).toHaveAttribute("aria-disabled", "true");
  });

  it("offers nothing until the core has said who can be asked", async () => {
    // A core that answers nothing for the offer: an older one.
    mockIPC(
      (cmd) => {
        if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
        if (cmd === "opened_chats") return [CHAT];
        // A chat has a tab only from the stored layout (#4758): this one is on alpha's strip.
        if (cmd === "reopened_layout") return aTabForEachChat([CHAT], () => "alpha");
        if (cmd === "plane_sidebar")
          return {
            root: PLANE,
            personas: ["devops"],
            persona: null,
            unfiled: [],
            workspaces: [{ name: "alpha", path: ALPHA, vision: "", todos: [], chats: [CHAT] }],
          };
        if (["chat_states", "chats_that_would_not_start", "running_sessions"].includes(cmd))
          return [];
        return null;
      },
      { shouldMockEvents: true },
    );
    render(<App />);
    await screen.findByTestId("pane");
    await settled();

    expect(within(await chatMenu()).queryByRole("menuitem", { name: "Ask" })).toBeNull();
  });
});
