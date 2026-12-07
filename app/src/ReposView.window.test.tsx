// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { REPOS_MODEL_CHANGED, type ReposModel, type ReposModelChanged } from "./bindings";
import { ReposView } from "./ReposView";
import { FIRST_RETRY_MS } from "./reposViewFollow";
import {
  FINISHED,
  NOT_READ,
  PLANE,
  UNFINISHED,
  WORKSPACE,
  aFolder,
  aModel,
  aRepo,
  aWorkspace,
  anEvent,
  reading,
} from "./ReposView.fixtures";

/**
 * **The unmounted Repos view over a stand-in core** (V3, #8135): it asks `repos_model` once on
 * mount, then follows `repos-model-changed` in `generation` order (R-304's window side, design
 * §7.2). Nothing here starts the core: the model and the events are the typed fixture.
 */

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

/** A stand-in core whose `repos_model` answers are the test's to give, one ask at a time. */
function aCore() {
  const asks: ((model: ReposModel) => void)[] = [];
  mockIPC(
    (cmd) => {
      if (cmd !== "repos_model") return undefined;
      return new Promise<ReposModel>((answer) => asks.push(answer));
    },
    { shouldMockEvents: true },
  );
  return {
    asks,
    /** Answers the `n`th ask (from 1) with `model`. */
    answer: async (n: number, model: ReposModel) => {
      await waitFor(() => expect(asks.length).toBeGreaterThanOrEqual(n));
      await act(async () => asks[n - 1](model));
    },
  };
}

const said = (event: ReposModelChanged) => act(() => emit(REPOS_MODEL_CHANGED, event));

/** The names the list draws, in its order. */
const names = (): string[] =>
  within(screen.getByRole("grid", { name: "Branch folders" }))
    .queryAllByRole("row")
    .map((row) => row.querySelector('[data-part="label"]')?.textContent ?? "")
    .filter((name) => name !== "");

const modelOf = (branches: string[], generation: number): ReposModel =>
  aModel(
    [
      aWorkspace([
        aRepo(
          "purlis",
          branches.map((b) => aFolder("purlis", b, UNFINISHED)),
        ),
      ]),
    ],
    generation,
  );

describe("the view follows the core's model in generation order (R-304, design §7.2)", () => {
  it("a_dropped_generation_asks_for_the_whole_model_once", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, modelOf(["a"], 0));
    await waitFor(() => expect(names()).toEqual(["a"]));

    await said(
      anEvent(1, modelOf(["a", "b"], 1), { upserted: [aFolder("purlis", "b", UNFINISHED)] }),
    );
    await said(
      anEvent(2, modelOf(["a", "b", "c"], 2), { upserted: [aFolder("purlis", "c", UNFINISHED)] }),
    );
    await waitFor(() => expect(names()).toEqual(["a", "b", "c"]));
    expect(core.asks).toHaveLength(1);

    // Generation 3 never came: 4 is a gap, so the view asks for the whole model again, once,
    // and 4's own row is not drawn from the event.
    await said(
      anEvent(4, modelOf(["a", "b", "c", "e"], 4), {
        upserted: [aFolder("purlis", "e", UNFINISHED)],
      }),
    );
    await waitFor(() => expect(core.asks).toHaveLength(2));
    // Held while that ask is out, then dropped with the answer at generation 5.
    await said(anEvent(5, modelOf(["x"], 5), { upserted: [aFolder("purlis", "x", UNFINISHED)] }));
    expect(core.asks).toHaveLength(2);

    await core.answer(2, modelOf(["d", "e"], 5));
    await waitFor(() => expect(names()).toEqual(["d", "e"]));
    expect(core.asks).toHaveLength(2);
  });

  it("events_that_arrive_while_the_model_is_asked_are_applied_after_it", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await waitFor(() => expect(core.asks).toHaveLength(1));

    // While the ask is out: 3, which the answer already holds, and 4, which it does not.
    await said(
      anEvent(3, modelOf(["a", "three"], 3), {
        upserted: [aFolder("purlis", "three", UNFINISHED)],
      }),
    );
    await said(
      anEvent(4, modelOf(["a", "four"], 4), { upserted: [aFolder("purlis", "four", UNFINISHED)] }),
    );
    expect(screen.queryByText("three")).toBeNull();
    expect(screen.queryByText("four")).toBeNull();

    await core.answer(1, modelOf(["a"], 3));
    await waitFor(() => expect(names()).toEqual(["a", "four"]));
    expect(core.asks).toHaveLength(1);
  });

  it("a_failed_ask_is_asked_again_when_the_next_event_comes", async () => {
    let asks = 0;
    mockIPC(
      (cmd) => {
        if (cmd !== "repos_model") return undefined;
        asks += 1;
        if (asks === 1) throw new Error("the project is still opening");
        return modelOf(["a"], 3);
      },
      { shouldMockEvents: true },
    );
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await waitFor(() => expect(asks).toBe(1));
    // The event is held while the second ask it causes is out, then applied after it.
    await said(
      anEvent(4, modelOf(["a", "four"], 4), { upserted: [aFolder("purlis", "four", UNFINISHED)] }),
    );
    await waitFor(() => expect(names()).toEqual(["a", "four"]));
    expect(asks).toBe(2);
  });

  it("an_event_for_another_project_is_not_followed", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, modelOf(["a"], 0));
    await waitFor(() => expect(names()).toEqual(["a"]));

    await said({
      ...anEvent(7, modelOf(["z"], 7), { upserted: [aFolder("purlis", "z", UNFINISHED)] }),
      plane: "/elsewhere",
    });
    await said(
      anEvent(1, modelOf(["a", "b"], 1), { upserted: [aFolder("purlis", "b", UNFINISHED)] }),
    );
    await waitFor(() => expect(names()).toEqual(["a", "b"]));
    expect(core.asks).toHaveLength(1);
  });

  it("a_gone_row_leaves_the_list_and_a_changed_row_keeps_its_place", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, modelOf(["a", "b", "c"], 0));
    await waitFor(() => expect(names()).toEqual(["a", "b", "c"]));

    const finishedB = aFolder("purlis", "b", FINISHED);
    await said(
      anEvent(1, modelOf(["b", "c"], 1), {
        upserted: [finishedB],
        gone: [aFolder("purlis", "a", UNFINISHED).id],
      }),
    );
    await waitFor(() => expect(names()).toEqual(["b", "c"]));
    const b = screen.getByRole("row", { name: "b" });
    expect(within(b).getByRole("img", { name: "Finished" })).toBeTruthy();
    expect(b).toHaveAccessibleDescription("Finished");
  });
});

describe("a failed ask is asked again (#8608's review)", () => {
  it("a_failed_first_ask_is_asked_again_on_a_timer_with_no_event", async () => {
    // The project still opening: `repos_model` refuses before the window holds the view, so no
    // event will come to ask again.
    vi.useFakeTimers();
    let asks = 0;
    mockIPC(
      (cmd) => {
        if (cmd !== "repos_model") return undefined;
        asks += 1;
        if (asks === 1) throw new Error("the project is still opening");
        return modelOf(["a"], 0);
      },
      { shouldMockEvents: true },
    );
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(asks).toBe(1);
    await act(() => vi.advanceTimersByTimeAsync(FIRST_RETRY_MS - 1));
    expect(asks).toBe(1);
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(asks).toBe(2);
    expect(names()).toEqual(["a"]);
  });

  it("a_retry_waits_longer_each_time_and_stops_when_the_view_goes", async () => {
    vi.useFakeTimers();
    let asks = 0;
    mockIPC(
      (cmd) => {
        if (cmd !== "repos_model") return undefined;
        asks += 1;
        throw new Error("the project is still opening");
      },
      { shouldMockEvents: true },
    );
    const { unmount } = render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await act(() => vi.advanceTimersByTimeAsync(0));
    await act(() => vi.advanceTimersByTimeAsync(FIRST_RETRY_MS));
    expect(asks).toBe(2);
    // The second wait is twice the first.
    await act(() => vi.advanceTimersByTimeAsync(FIRST_RETRY_MS * 2 - 1));
    expect(asks).toBe(2);
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(asks).toBe(3);
    unmount();
    await act(() => vi.advanceTimersByTimeAsync(FIRST_RETRY_MS * 64));
    expect(asks).toBe(3);
  });
});

describe("the view tells the app it is closed (R-305, V2.5's Viewers)", () => {
  it("unmounted_the_view_tells_the_app_once_that_it_is_closed", async () => {
    const sent: { cmd: string; plane: unknown }[] = [];
    mockIPC(
      (cmd, args) => {
        if (cmd.startsWith("plugin:")) return undefined;
        sent.push({ cmd, plane: (args as { plane?: unknown } | undefined)?.plane });
        return cmd === "repos_model" ? modelOf(["a"], 0) : null;
      },
      { shouldMockEvents: true },
    );
    const { unmount } = render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await waitFor(() => expect(names()).toEqual(["a"]));
    expect(sent.filter((one) => one.cmd === "repos_view_closed")).toEqual([]);

    unmount();
    await waitFor(() =>
      expect(sent.filter((one) => one.cmd === "repos_view_closed")).toEqual([
        { cmd: "repos_view_closed", plane: PLANE },
      ]),
    );
    expect(sent.map((one) => one.cmd)).toEqual(["repos_model", "repos_view_closed"]);
  });

  it("the_close_waits_for_the_ask_it_follows", async () => {
    // `repos_model` answers off the window's thread and the close on it, so a close sent at
    // once could land first and leave the window holding the plane.
    const answers: ((model: ReposModel) => void)[] = [];
    const sent: string[] = [];
    mockIPC(
      (cmd) => {
        if (cmd.startsWith("plugin:")) return undefined;
        sent.push(cmd);
        if (cmd === "repos_model") return new Promise<ReposModel>((answer) => answers.push(answer));
        return null;
      },
      { shouldMockEvents: true },
    );
    const { unmount } = render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await waitFor(() => expect(answers).toHaveLength(1));
    unmount();
    await act(async () => {});
    expect(sent).toEqual(["repos_model"]);

    await act(async () => answers[0](modelOf(["a"], 0)));
    await waitFor(() => expect(sent).toEqual(["repos_model", "repos_view_closed"]));
  });
});

describe("the reading line counts its branches (R-341, R-408, R-634)", () => {
  const line = () => screen.getByTestId("repos-reading");

  it("the_reading_line_says_branch_at_one_and_branches_at_two", async () => {
    const core = aCore();
    const { unmount } = render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, reading({ done: 0, of: 1 }));
    await waitFor(() => expect(line()).toHaveTextContent(/^Reading 0 of 1 branch…$/));
    unmount();

    const again = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await again.answer(1, reading({ done: 1, of: 2 }));
    await waitFor(() => expect(line()).toHaveTextContent(/^Reading 1 of 2 branches…$/));
  });

  it("the_not_read_line_says_one_at_one", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, reading({ done: 1, of: 2 }));
    await waitFor(() => expect(screen.getByText("1 not read yet")).toBeTruthy());
  });

  it("before_its_first_listing_the_view_reads_and_does_not_say_it_has_no_repos", async () => {
    // D28.12: a workspace before its first listing answers `Reading { done: 0, of: 0 }`, no rows.
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, aModel([aWorkspace([], { kind: "reading", done: 0, of: 0 })]));
    await waitFor(() =>
      expect(screen.getByRole("grid", { name: "Branch folders" })).toHaveAttribute(
        "aria-busy",
        "true",
      ),
    );
    expect(screen.queryByText("No repos in this workspace")).toBeNull();
    expect(screen.queryByText(/No branch folders/)).toBeNull();
    // Nothing is counted yet, so the line says no count (ruled on #8608's review).
    expect(screen.getByTestId("repos-reading")).toHaveTextContent(/^Reading branches…$/);
  });

  it("with_repos_and_no_folders_the_view_says_one_sentence", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, aModel([aWorkspace([aRepo("purlis", [])])]));
    await waitFor(() =>
      expect(screen.getByText("No branch folders. Chats cut one as they start.")).toBeTruthy(),
    );
  });

  it("a_rows_mark_is_its_icon_named_by_its_state_in_the_lead_itself", async () => {
    // `list.css` sizes a lead's own icon (`[data-part="lead"] > svg`) to the text: a mark in a
    // wrapper would draw at 24 px whatever the text's size.
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(1, modelOf(["a"], 0));
    await waitFor(() => expect(names()).toEqual(["a"]));
    const mark = screen.getByRole("img", { name: "Not finished" });
    expect(mark.tagName.toLowerCase()).toBe("svg");
    expect(mark.parentElement).toHaveAttribute("data-part", "lead");
  });

  it("a_folder_not_read_has_no_mark", async () => {
    const core = aCore();
    render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
    await core.answer(
      1,
      aModel([
        aWorkspace([aRepo("purlis", [aFolder("purlis", "n", NOT_READ)])], {
          kind: "reading",
          done: 0,
          of: 1,
        }),
      ]),
    );
    await waitFor(() => expect(names()).toEqual(["n"]));
    expect(
      within(screen.getByRole("grid", { name: "Branch folders" })).queryAllByRole("img"),
    ).toHaveLength(0);
  });
});
