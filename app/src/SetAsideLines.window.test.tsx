// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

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
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { REPOS_MODEL_CHANGED, type ReposModel, type SetAsideNotice } from "./bindings";
import { revealSaid } from "./actions";
import { showTheExplorer } from "./test-strips";
import App from "./App";
import { forgetThisLaunch } from "./regions";
import { aModel, anEvent, aWorkspace } from "./ReposView.fixtures";
import { SET_ASIDE_NEXT_STEP, forgetDismissed } from "./SetAsideLines";

/**
 * **R-641 and R-124: a folder purlis set aside, on the Explorer's notice line** (A4.3, #8160;
 * D24.6, D25.5, design UI.8). Until X1 mounts Repos, the Explorer draws
 * `ReposModel.set_aside_notices` beside the read refusal's line: one Notice per standing mark of
 * the workspace, with its sentence, its path and the next step word for word, **Reveal in
 * {Finder}** (`folder_reveal`, naming the mark and never a path) and **Dismiss**, which hides it
 * until the project is next opened. Nothing is drawn while `view_is_mounted` is true. Over a
 * fixture model; nothing starts the core.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;
const STATE = "/home/dev/.local/share/purlis/state/7f3a";

const aNotice = (mark: string, ws: string, sentence: string, piece: string): SetAsideNotice => {
  const path = `${STATE}/trash/${mark}/${piece}`;
  return { mark, ws, sentence: `${sentence} It is at \`${path}\`.`, path };
};

const IN_USE =
  "purlis moved this folder aside and could not finish: something has files open in it.";
const CHANGED = "purlis kept this folder aside: files changed while it was being removed.";
const ONE = aNotice("01KBQ0Z8M2Y3V4W5X6Y7Z8A9B0", "alpha", IN_USE, "fix-login");
const TWO = aNotice("01KBQ0Z8M2Y3V4W5X6Y7Z8A9B1", "alpha", CHANGED, "spike");
const BETAS = aNotice("01KBQ0Z8M2Y3V4W5X6Y7Z8A9B2", "beta", CHANGED, "other");

/** The model the core answers: alpha's two notices and beta's one. */
const modelOf = (over: Partial<ReposModel> = {}): ReposModel => ({
  ...aModel([aWorkspace([])]),
  set_aside_notices: [ONE, TWO, BETAS],
  ...over,
});

type Asked = { cmd: string; args: Record<string, unknown> };

/** One workspace with one clone, its Repos model `model`, and `folder_reveal` answered `ok`.
 *  With `held`, `repos_model` answers only when the test lets it (`held.answer()`). */
function core(
  model: ReposModel,
  reveal: () => unknown = () => null,
  held?: { answer?: () => void },
  /** `"restored"`: no project at launch; the last quit's window set puts it back, through
   *  App's `openInto`. */
  start: "launch" | "restored" = "launch",
) {
  const asked: Asked[] = [];
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      asked.push({ cmd, args: a });
      if (cmd === "repos_model")
        return held === undefined
          ? model
          : new Promise<ReposModel>((answer) => {
              held.answer = () => answer(model);
            });
      if (cmd === "folder_reveal") return reveal();
      if (cmd === "open_plane") return { plane: a.path, ask: null };
      if (cmd === "plane_at_launch")
        return start === "launch"
          ? { plane: PLANE, from: PLANE, why: null }
          : { plane: null, from: null, why: null };
      if (cmd === "planes_to_restore")
        return {
          windows: start === "restored" ? [{ planes: [PLANE], active: 0 }] : [],
          dropped: [],
          gone: [],
        };
      if (cmd === "opened_chats") return [];
      if (cmd === "plane_sidebar")
        return {
          root: PLANE,
          personas: ["steward"],
          persona: "steward",
          unfiled: [],
          workspaces: [{ name: "alpha", path: ALPHA, vision: "", todos: [], chats: [] }],
        };
      if (cmd === "workspace_panels")
        return {
          workspace: a.workspace,
          repos: ["svc"],
          paths: { svc: `${ALPHA}/svc` },
          absent: [],
          refused: [],
          todos: [],
          todos_refused: null,
          personas: ["steward"],
          persona: "steward",
        };
      if (cmd === "workspace_repos")
        return { workspace: a.workspace, repos: [], cache_refused: null };
      if (cmd === "worktree_list") return [];
      if (cmd === "reopened_focuses") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "alerts_everywhere") return [{ plane: PLANE, alerts: [], stopped: null }];
      return null;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
  forgetDismissed(PLANE);
});
afterEach(async () => {
  cleanup();
  // The Explorer's follow lets go after the turn it was dropped in: let it, so the next test
  // asks its own core.
  await new Promise((done) => setTimeout(done));
  clearMocks();
});

const lines = () => screen.queryAllByTestId("set-aside-line");
const lineOf = (notice: SetAsideNotice) =>
  lines()
    .find((line) => line.textContent?.includes(notice.path))
    ?.closest("[data-cause]") as HTMLElement | undefined;
/** The line of `notice`, which must be drawn. */
const drawn = (notice: SetAsideNotice): HTMLElement => {
  const line = lineOf(notice);
  if (line === undefined) throw new Error(`no line for ${notice.mark}`);
  return line;
};

describe("a folder purlis set aside, on the Explorer's notice line (R-641)", () => {
  it("draws one line per notice of the workspace with its sentence, path and next step", async () => {
    core(modelOf());
    render(<App />);
    await showTheExplorer();

    await waitFor(() => expect(lines()).toHaveLength(2));
    expect(lines().map((line) => line.textContent)).toEqual([
      `${IN_USE} It is at ${ONE.path}. ${SET_ASIDE_NEXT_STEP}`,
      `${CHANGED} It is at ${TWO.path}. ${SET_ASIDE_NEXT_STEP}`,
    ]);
    // Word for word, as D21.2's draft has it.
    expect(SET_ASIDE_NEXT_STEP).toBe(
      "Take what you need from it, then delete it. purlis then finishes the removal by itself.",
    );
    // The path is drawn as a path.
    expect(within(drawn(ONE)).getByText(ONE.path).tagName).toBe("CODE");
    expect(drawn(ONE).getAttribute("data-cause")).toBe(`set-aside:${ONE.mark}`);
    // Another workspace's is not this one's line.
    expect(lineOf(BETAS)).toBeUndefined();
  });

  it("reveals with the window's reveal label, naming the mark and never a path (R-124)", async () => {
    const asked = core(modelOf());
    render(<App />);
    await showTheExplorer();
    const line = await waitFor(() => drawn(TWO));

    await userEvent.click(
      within(line).getByRole("button", { name: revealSaid(navigator.platform) }),
    );

    await waitFor(() =>
      expect(asked.filter((one) => one.cmd === "folder_reveal").map((one) => one.args)).toEqual([
        { plane: PLANE, ws: "alpha", mark: TWO.mark },
      ]),
    );
  });

  it("says why on its line where the reveal was refused", async () => {
    core(modelOf(), () => {
      throw "purlis could not open the folder it set aside: Too many levels of symbolic links";
    });
    render(<App />);
    await showTheExplorer();
    const line = await waitFor(() => drawn(ONE));

    await userEvent.click(
      within(line).getByRole("button", { name: revealSaid(navigator.platform) }),
    );

    expect(await within(line).findByText(/Too many levels of symbolic links/)).toBeVisible();
  });

  it("hides a dismissed line until the project is opened again, through App's own open", async () => {
    core(modelOf());
    const first = render(<App />);
    await showTheExplorer();
    const line = await waitFor(() => drawn(ONE));

    await userEvent.click(within(line).getByRole("button", { name: /Dismiss/ }));

    await waitFor(() => expect(lineOf(ONE)).toBeUndefined());
    expect(lineOf(TWO)).toBeDefined();
    // A later event of the model does not bring it back.
    await act(() => emit(REPOS_MODEL_CHANGED, { ...anEvent(1, modelOf()), plane: PLANE }));
    expect(lineOf(ONE)).toBeUndefined();

    // The window opens the project again, through App's own open (a restore does): it comes back.
    first.unmount();
    await new Promise((done) => setTimeout(done));
    clearMocks();
    core(modelOf(), () => null, undefined, "restored");
    render(<App />);
    await showTheExplorer();
    await waitFor(() => expect(lineOf(ONE)).toBeDefined());
  });

  it("takes a line away when its notice leaves the feed, and draws one an event adds", async () => {
    core(modelOf());
    render(<App />);
    await showTheExplorer();
    await waitFor(() => expect(lines()).toHaveLength(2));

    // ONE is settled: its mark is gone from the model, with no Dismiss pressed.
    await act(() =>
      emit(REPOS_MODEL_CHANGED, {
        ...anEvent(1, modelOf({ set_aside_notices: [TWO, BETAS] })),
        plane: PLANE,
      }),
    );
    await waitFor(() => expect(lineOf(ONE)).toBeUndefined());
    expect(lineOf(TWO)).toBeDefined();

    // Another is set aside while the project is open: its line comes with no reopen.
    const THREE = aNotice("01KBQ0Z8M2Y3V4W5X6Y7Z8A9B3", "alpha", IN_USE, "third");
    await act(() =>
      emit(REPOS_MODEL_CHANGED, {
        ...anEvent(2, modelOf({ set_aside_notices: [TWO, THREE, BETAS] })),
        plane: PLANE,
      }),
    );
    await waitFor(() => expect(lineOf(THREE)).toBeDefined());
    expect(lines()).toHaveLength(2);
  });

  it("draws nothing while the Repos view is mounted, and does draw once it is not", async () => {
    const held: { answer?: () => void } = {};
    const asked = core(modelOf({ view_is_mounted: true }), () => null, held);
    render(<App />);
    await showTheExplorer();
    await waitFor(() => expect(asked.some((one) => one.cmd === "repos_model")).toBe(true));
    await waitFor(() => expect(held.answer).toBeDefined());

    // The answer lands: it carries three notices and says the view is mounted.
    await act(async () => held.answer?.());
    await act(async () => {});
    expect(lines()).toEqual([]);

    // The positive control: the same notices, once the view is no longer mounted, are drawn. So
    // the answer was heard, and the guard is what held them back.
    await act(() =>
      emit(REPOS_MODEL_CHANGED, {
        ...anEvent(1, modelOf({ view_is_mounted: false })),
        plane: PLANE,
      }),
    );
    await waitFor(() => expect(lines()).toHaveLength(2));
  });

  it("says Reveal in the file manager of each platform", () => {
    expect(revealSaid("MacIntel")).toBe("Reveal in Finder");
    expect(revealSaid("Win32")).toBe("Reveal in File Explorer");
    expect(revealSaid("Linux x86_64")).toBe("Reveal in Files");
  });
});
