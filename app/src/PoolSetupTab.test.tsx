// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { questionSettles } from "./approvePlane.testkit";
import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import { POOL_NETWORK_CHECKED, type PoolSetupShown, type PoolSetupStep } from "./bindings";
import { PoolSetup } from "./PoolSetup";
import { forgetPools, markPoolOwned, usePools } from "./pools";

const step = (id: string, name: string, state: string, more: Partial<PoolSetupStep> = {}) =>
  ({
    id,
    name,
    state,
    line: null,
    findings: [],
    next: null,
    skippable: false,
    see: null,
    checks: [],
    other: null,
    machine: null,
    cause: null,
    also: null,
    parts: [],
    undo: null,
    prefill: null,
    forge: null,
    ...more,
  }) as PoolSetupStep;

const action = (id: string, label: string, url: string | null = null) => ({
  id,
  label,
  does: `${label}: what it does.`,
  command: null,
  url,
});

const setup = (at: string, steps: PoolSetupStep[], pool: string | null = null): PoolSetupShown => ({
  kind: "docker",
  pool,
  name: pool,
  at,
  steps,
  noticed: false,
  recommended: "docker",
  others: [],
  contexts: {
    names: [],
    recommended: null,
    chosen: null,
    pools: [],
    joining: false,
    pinned: null,
    key_changed: false,
    signs_in: null,
    kubeconfig: null,
  },
});

const READY = setup("where", [
  step("where", "Where chats run", "current", {
    findings: ["Docker is ready."],
    next: action("use-docker", "Continue with Docker"),
  }),
  step("pool", "Pool", "later"),
]);

const CHOSEN = setup("pool", [
  step("where", "Where chats run", "done", { line: "Docker on this machine" }),
  step("pool", "Pool", "current", { next: action("create-pool", "Create the pool") }),
]);

const MADE = setup(
  "signins",
  [
    step("where", "Where chats run", "done", { line: "Docker on this machine" }),
    step("pool", "Pool", "done", { line: "dev-box" }),
    step("signins", "Sign-ins", "current", {
      findings: ["This pool has none yet."],
      next: action("choose-profiles", "Choose profiles"),
    }),
  ],
  "dev-box",
);

const MISSING = setup("where", [
  step("where", "Where chats run", "attention", {
    findings: ["You need Docker first."],
    next: action("get-docker", "Open Docker's install page", "https://docs.docker.com/"),
  }),
  step("pool", "Pool", "later"),
]);

const mock = vi.hoisted(() => ({
  openUrl: vi.fn(async () => undefined),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: mock.openUrl }));

/** The radio of purlis's runner image, which runs chats and builds nothing (#9610). */
const RUNS_CHATS = /^Runs chats(?! and)/;

type Calls = { cmd: string; args: unknown }[];

function core(
  answers: () => PoolSetupShown,
  more: Record<string, (args: unknown) => unknown> = {},
) {
  const calls: Calls = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "pool_setup") return answers();
    if (cmd in more) return more[cmd]?.(args);
    if (cmd === "runner_image_of_this_version") return { state: "ours", image: "img@sha256:a" };
    return null;
  });
  return calls;
}

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
  // The pools store outlives a render: what one test read is the next one's first picture.
  forgetPools();
});

describe("PoolSetup", () => {
  it("a refused add keeps the pool: the bar names it and says why, and Check pool runs doctor", async () => {
    const refused = {
      ...CHOSEN,
      pool_state: { pool: "lab", state: "refused", reason: "the disk on lab is full" },
    };
    const calls = core(() => refused, { pool_setup_check_again: () => refused });
    render(<PoolSetup plane="p" />);
    expect(await screen.findByText("Not added: pool lab")).toBeInTheDocument();
    expect(screen.getByText(/the disk on lab is full/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Check pool" }));
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "pool_setup_check_again")).toBe(true),
    );
  });

  it("Forget pool… on a refused add asks what may be left, then forgets the kept refusal", async () => {
    const refused = {
      ...CHOSEN,
      pool_state: { pool: "lab", state: "refused", reason: "no room" },
    };
    const calls = core(() => refused, { pool_setup_forget_refused: () => null });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Forget pool…" }));
    expect(calls.some((call) => call.cmd === "pool_setup_forget_refused")).toBe(false);
    const asked = await screen.findByRole("alertdialog", { name: "Forget pool lab?" });
    const left = within(asked).getByRole("list", { name: /What may be left on/ });
    expect(
      within(left)
        .getAllByRole("listitem")
        .map((one) => one.textContent),
    ).toEqual([
      "its runner's container and home volume",
      "the browsers it ran",
      "the logins given on it",
    ]);
    // Nothing was made, so there is nothing to Remove.
    expect(within(asked).queryByRole("button", { name: "Remove" })).not.toBeInTheDocument();
    await userEvent.click(within(asked).getByRole("button", { name: "Forget it here" }));
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "pool_setup_forget_refused")).toBe(true),
    );
  });

  it("forgets a refusal of pool a in the tab, not in Settings, where pool b was made", async () => {
    const both = {
      ...MADE,
      pool: "b",
      pool_state: { pool: "a", state: "refused", reason: "no room" },
    };
    const calls = core(() => both, { pool_setup_forget_refused: () => null });
    render(<PoolSetup plane="p" />);
    const page = renderHook(() => usePools().page);
    await userEvent.click(await screen.findByRole("button", { name: "Forget pool…" }));
    await userEvent.click(await screen.findByRole("button", { name: "Forget it here" }));
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "pool_setup_forget_refused")).toBe(true),
    );
    expect(page.result.current.pool).toBeUndefined();
  });

  it("forgets a made pool in the tab where its state is not a refusal", async () => {
    const down = { ...MADE, pool_state: { pool: "dev-box", state: "unreachable", reason: null } };
    const calls = core(() => down, { forget_docker_pool: () => null });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Forget pool…" }));
    await userEvent.click(await screen.findByRole("button", { name: "Forget it here" }));
    await waitFor(() => expect(calls.some((call) => call.cmd === "forget_docker_pool")).toBe(true));
    expect(calls.some((call) => call.cmd === "pool_setup_forget_refused")).toBe(false);
  });

  it("offers Remove only where the machine answers", async () => {
    const answers = {
      ...MADE,
      pool_state: { pool: "dev-box", state: "runner-gone", reason: null },
    };
    core(() => answers);
    const { unmount } = render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Forget pool…" }));
    expect(await screen.findByRole("button", { name: "Remove" })).toBeInTheDocument();
    unmount();
    cleanup();
    forgetPools();
    const silent = { ...MADE, pool_state: { pool: "dev-box", state: "unreachable", reason: null } };
    core(() => silent);
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Forget pool…" }));
    await screen.findByRole("alertdialog");
    expect(screen.queryByRole("button", { name: "Remove" })).not.toBeInTheDocument();
  });

  it("draws one bar from the kept link's standing, where Pool setup says no state", async () => {
    core(() => MADE, {
      pool_setup_standing: () => ({
        state: "unreachable",
        cause: "unreachable",
        attempt: 2,
        next_try_in_ms: 4000,
        last_link: [],
        rtt_ms: null,
        last_found: null,
      }),
    });
    render(<PoolSetup plane="p" />);

    expect(await screen.findByText("Unreachable: pool dev-box")).toBeTruthy();
    expect(screen.getByText("Try 2")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Try now" })).toHaveLength(1);
  });

  it("Try now tries the forward again, not only a read", async () => {
    const down = {
      ...MADE,
      pool_state: { pool: "dev-box", state: "unreachable", reason: null },
    };
    const calls = core(() => down, { pool_setup_try_now: () => down });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Try now" }));
    await waitFor(() => expect(calls.some((call) => call.cmd === "pool_setup_try_now")).toBe(true));
  });

  it("shows each step's state as the core read it", async () => {
    core(() => READY);
    render(<PoolSetup plane="p" />);
    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
    expect(screen.getByText("Docker is ready.")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Pool/ })).toHaveProperty("disabled", true);
  });

  it("says what the button does before it is pressed", async () => {
    core(() => READY);
    render(<PoolSetup plane="p" />);
    expect(await screen.findByText("Continue with Docker: what it does.")).toBeTruthy();
  });

  it("keeps the choice of Docker and moves on to the Pool step", async () => {
    let now = READY;
    const calls = core(() => now, {
      pool_setup_choose_docker: () => {
        now = CHOSEN;
        return null;
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Continue with Docker" }));
    expect(await screen.findByRole("heading", { name: "Name your pool" })).toBeTruthy();
    expect(calls.some((call) => call.cmd === "pool_setup_choose_docker")).toBe(true);
  });

  it("says on the Pool step which Docker is used, where another was passed over", async () => {
    const none = "A pool is a named place your chats run. There isn't one yet.";
    const used = "purlis uses the Docker at /home/me/.colima/default/docker.sock.";
    core(() => ({
      ...CHOSEN,
      steps: CHOSEN.steps.map((one) =>
        one.id === "pool" ? { ...one, findings: [none, used] } : one,
      ),
    }));
    render(<PoolSetup plane="p" />);
    await screen.findByRole("heading", { name: "Name your pool" });
    expect(screen.getByText(used)).toBeInTheDocument();
    expect(screen.queryByText(none)).not.toBeInTheDocument();
  });

  /** The tab on Where with Continue pressed twice, each reading left for the test to answer. */
  const pressedTwice = async () => {
    const answers: ((shown: PoolSetupShown) => void)[] = [];
    mockIPC((cmd) => {
      if (cmd !== "pool_setup") return null;
      return new Promise<PoolSetupShown>((answer) => answers.push(answer));
    });
    render(<PoolSetup plane="p" />);
    await waitFor(() => expect(answers).toHaveLength(1));
    answers[0]?.(READY);
    const go = await screen.findByRole("button", { name: "Continue with Docker" });
    await userEvent.click(go);
    await waitFor(() => expect(answers).toHaveLength(2));
    await userEvent.click(go);
    await waitFor(() => expect(answers).toHaveLength(3));
    return answers;
  };

  it("moves on with a reading's answer though Continue was pressed again before it came (#10966)", async () => {
    const answers = await pressedTwice();
    // The second press's reading is still on its way, as one always is where presses are faster.
    answers[1]?.(CHOSEN);
    expect(await screen.findByRole("heading", { name: "Name your pool" })).toBeInTheDocument();
  });

  it("never goes back to an older reading that answers after a newer one (#10966)", async () => {
    const answers = await pressedTwice();
    answers[2]?.(CHOSEN);
    await screen.findByRole("heading", { name: "Name your pool" });
    await act(async () => {
      answers[1]?.(READY);
      await new Promise((done) => setTimeout(done, 0));
    });
    expect(screen.getByRole("heading", { name: "Name your pool" })).toBeInTheDocument();
  });

  it("makes a real pool on the step's own button and goes on", async () => {
    let now = CHOSEN;
    const calls = core(() => now, {
      pool_setup_create: () => {
        now = MADE;
        return { breaks: [] };
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    expect(calls.some((call) => call.cmd === "pool_setup_create")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    expect(
      await screen.findByRole("heading", { name: "Choose the profiles for this pool" }),
    ).toBeTruthy();
    const added = calls.find((call) => call.cmd === "pool_setup_create");
    expect(added?.args).toMatchObject({ adding: { name: "dev-box", image: "img@sha256:a" } });
  });

  it("says the runner image is downloading while its make is on that step, with the seconds", async () => {
    const calls = core(() => CHOSEN, {
      pool_setup_create: () => new Promise(() => {}),
      start_chat_step: (args: unknown) => {
        const asked = (args as { start: string }).start;
        const named = calls.find((call) => call.cmd === "pool_setup_create")?.args as
          { start: string } | undefined;
        return named?.start === asked ? { name: "image_pull", sent: null } : null;
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    await waitFor(() =>
      expect(screen.getByRole("status").textContent).toBe(
        "Downloading the runner image to dev-box…",
      ),
    );
    expect(screen.getByText(/^\d+ s$/)).toBeTruthy();
    const added = calls.find((call) => call.cmd === "pool_setup_create");
    expect((added?.args as { start: string }).start).toMatch(/^[0-9A-HJKMNP-TV-Z]{26}$/);
  });

  const KEY = {
    algorithm: "ssh-ed25519",
    fingerprint: "SHA256:abc",
    file_there: "/etc/ssh/key.pub",
  };
  const ELSEWHERE = {
    identity: null,
    host: "lab",
    key: null,
    known: null,
    trusted: null,
    now: null,
    engine: "engine-there",
    tls: null,
    ca: null,
    trusted_ca: null,
    ca_now: null,
    context: null,
  };
  it.each([
    ["SSH", { ...ELSEWHERE, route: "ssh://me@lab", over: "ssh", trusted: KEY }, KEY.fingerprint],
    [
      "Docker's API over TLS",
      { ...ELSEWHERE, route: "tcp://lab:2376", over: "tls", trusted_ca: "7A:3F:91" },
      "7A:3F:91",
    ],
  ])(
    "makes the pool on the machine trusted over %s, never on this one",
    async (_, machine, trust) => {
      const calls = core(
        () =>
          setup("pool", [
            step("where", "Where chats run", "done"),
            step("connect", "Connect", "done", { machine }),
            step("pool", "Pool", "current"),
          ]),
        { pool_setup_create: () => new Promise(() => {}) },
      );
      render(<PoolSetup plane="p" />);
      await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
      const create = screen.getByRole("button", { name: "Create the pool" });
      await waitFor(() => expect(create).toHaveProperty("disabled", false));
      await userEvent.click(create);
      await waitFor(() =>
        expect(calls.some((call) => call.cmd === "pool_setup_create")).toBe(true),
      );
      expect(calls.find((call) => call.cmd === "pool_setup_create")?.args).toMatchObject({
        adding: { name: "dev-box", on: machine.route, trust },
      });
    },
  );

  it("still says the pool is being made when Settings is left and opened again, then goes on", async () => {
    let now = CHOSEN;
    let finish: (made: { breaks: string[] }) => void = () => undefined;
    const calls = core(() => now, {
      pool_setup_create: () => new Promise((done) => (finish = done)),
    });
    const { unmount } = render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    await waitFor(() => expect(calls.some((call) => call.cmd === "pool_setup_create")).toBe(true));

    // Settings is left, which takes the page away, and opened again while the make goes on.
    unmount();
    render(<PoolSetup plane="p" />);

    expect(await screen.findByText(/^Making the pool and its runner/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Create the pool" })).toBeNull();

    // Made, and the page that came back goes on by itself.
    now = MADE;
    finish({ breaks: [] });
    expect(
      await screen.findByRole("heading", { name: "Choose the profiles for this pool" }),
    ).toBeTruthy();
    expect(calls.filter((call) => call.cmd === "pool_setup_create")).toHaveLength(1);
  });

  it("says a refusal once: one that was on the page is gone when Settings is opened again", async () => {
    core(() => CHOSEN, {
      pool_setup_create: () => {
        throw "a pool named dev-box is on this machine";
      },
    });
    const { unmount } = render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    const create = screen.getByRole("button", { name: "Create the pool" });
    await waitFor(() => expect(create).toHaveProperty("disabled", false));
    await userEvent.click(create);
    await screen.findByText("a pool named dev-box is on this machine");

    unmount();
    render(<PoolSetup plane="p" />);

    await screen.findByRole("textbox", { name: /Name/ });
    expect(screen.queryByText("a pool named dev-box is on this machine")).toBeNull();
  });

  it("says a refusal that came while Settings was left, once it is opened again", async () => {
    let refuse: (why: string) => void = () => undefined;
    const calls = core(() => CHOSEN, {
      pool_setup_create: () => new Promise((_, no) => (refuse = no)),
    });
    const { unmount } = render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    const create = screen.getByRole("button", { name: "Create the pool" });
    await waitFor(() => expect(create).toHaveProperty("disabled", false));
    await userEvent.click(create);
    await waitFor(() => expect(calls.some((call) => call.cmd === "pool_setup_create")).toBe(true));

    unmount();
    await act(async () => refuse("its image can't be pulled"));
    render(<PoolSetup plane="p" />);

    expect(await screen.findByText("its image can't be pulled")).toBeTruthy();
  });

  it("keeps a refusal while the same place is set up, and drops it once another is chosen", async () => {
    let now = CHOSEN;
    core(() => now, {
      pool_setup_create: () => {
        throw "a pool named dev-box is on this machine";
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    const create = screen.getByRole("button", { name: "Create the pool" });
    await waitFor(() => expect(create).toHaveProperty("disabled", false));
    await userEvent.click(create);
    await screen.findByText("a pool named dev-box is on this machine");

    // Read again with nothing chosen anew: it stands.
    const readAgain = async () => {
      await act(async () => {
        window.dispatchEvent(new Event("focus"));
        await Promise.resolve();
      });
    };
    await readAgain();
    expect(screen.getByText("a pool named dev-box is on this machine")).toBeTruthy();

    // Another machine, then another one: what the first place said is no word on either.
    const on = (route: string) => ({
      ...setup("pool", [
        step("where", "Where chats run", "done"),
        step("connect", "Connect", "done", { machine: { ...ELSEWHERE, route, over: "ssh" } }),
        step("pool", "Pool", "current"),
      ]),
      kind: "remote-docker",
    });
    for (const route of ["ssh://me@lab", "ssh://me@attic"]) {
      now = on(route);
      await readAgain();
      await waitFor(() =>
        expect(screen.queryByText("a pool named dev-box is on this machine")).toBeNull(),
      );
      await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
      await screen.findByText("a pool named dev-box is on this machine");
    }
  });

  // Two pools set up on the same machine: nothing but the draft tells them apart (ADR 0144).
  const draftOf = (draft: string | null) => ({ ...CHOSEN, draft, name: "dev-box" });
  const comesBack = async () => {
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
      await Promise.resolve();
    });
  };
  const pressCreate = async () => {
    const create = await screen.findByRole("button", { name: "Create the pool" });
    await waitFor(() => expect(create).toHaveProperty("disabled", false));
    await userEvent.click(create);
  };

  it("says a pool is being made, and why it wasn't, on the draft it is made from and on no other", async () => {
    let now = draftOf("01mine");
    let refuse: (why: string) => void = () => undefined;
    const calls = core(() => now, {
      pool_setup_create: () => new Promise((_, no) => (refuse = no)),
    });
    const { unmount } = render(<PoolSetup plane="p" />);
    await pressCreate();
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "pool_setup_create")?.args).toMatchObject({
        draft: "01mine",
      }),
    );
    expect(screen.getByText(/^Making the pool and its runner/)).toBeTruthy();

    // Another draft is shown in its place, on the same page and then on a new one.
    now = draftOf("01theirs");
    await comesBack();
    await waitFor(() => expect(screen.queryByText(/^Making the pool and its runner/)).toBeNull());
    expect(screen.getByRole("button", { name: "Create the pool" })).toBeTruthy();
    unmount();
    const theirs = render(<PoolSetup plane="p" />);
    await screen.findByRole("textbox", { name: /Name/ });
    expect(screen.queryByText(/^Making the pool and its runner/)).toBeNull();

    await act(async () => refuse("its image can't be pulled"));
    await comesBack();
    expect(screen.queryByText("its image can't be pulled")).toBeNull();

    // It waits for its own draft.
    theirs.unmount();
    now = draftOf("01mine");
    render(<PoolSetup plane="p" />);
    expect(await screen.findByText("its image can't be pulled")).toBeTruthy();
  });

  it("shows no draft why another one's pool wasn't made", async () => {
    let now = draftOf("01mine");
    core(() => now, {
      pool_setup_create: () => {
        throw "a pool named dev-box is on this machine";
      },
    });
    render(<PoolSetup plane="p" />);
    await pressCreate();
    await screen.findByText("a pool named dev-box is on this machine");

    now = draftOf("01theirs");
    await comesBack();
    await waitFor(() =>
      expect(screen.queryByText("a pool named dev-box is on this machine")).toBeNull(),
    );
  });

  it("still says the pool is being made once the name typed for it has started its draft", async () => {
    let now = { ...CHOSEN, draft: null as string | null, name: null as string | null };
    const calls = core(() => now, {
      pool_setup_name: () => {
        now = draftOf("01first");
        return "01first";
      },
      pool_setup_create: () => new Promise(() => {}),
    });
    const { unmount } = render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await pressCreate();
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "pool_setup_create")?.args).toMatchObject({
        draft: "01first",
      }),
    );
    expect(screen.getByText(/^Making the pool and its runner/)).toBeTruthy();

    unmount();
    render(<PoolSetup plane="p" />);
    expect(await screen.findByText(/^Making the pool and its runner/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Create the pool" })).toBeNull();
  });

  it("keeps what was typed when the pool is refused, and says why", async () => {
    const calls = core(() => CHOSEN, {
      pool_setup_create: () => {
        throw "a pool named dev-box is on this machine";
      },
    });
    render(<PoolSetup plane="p" />);
    const box = await screen.findByRole("textbox", { name: /Name/ });
    await userEvent.type(box, "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    expect(await screen.findByText("a pool named dev-box is on this machine")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: /Name/ })).toHaveProperty("value", "dev-box");
    expect(calls.filter((call) => call.cmd === "pool_setup_create")).toHaveLength(1);
  });

  it("says when the image is a newer version's, and why it couldn't name one", async () => {
    core(() => CHOSEN, {
      runner_image_of_this_version: () => ({
        state: "newer",
        image: "new@sha256:b",
        version: "9.9",
      }),
    });
    const { unmount } = render(<PoolSetup plane="p" />);
    expect(await screen.findByText(/from purlis 9\.9\. An update to it is waiting/)).toBeTruthy();
    unmount();
    core(() => CHOSEN, {
      runner_image_of_this_version: () => ({ state: "none_named" }),
    });
    render(<PoolSetup plane="p" />);
    expect(await screen.findByRole("textbox", { name: /Image, by digest/ })).toBeTruthy();
  });

  it("makes nothing where Docker changed since the step was read", async () => {
    let now = CHOSEN;
    const calls = core(() => now);
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    now = MISSING;
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    expect(await screen.findByRole("button", { name: "Open Docker's install page" })).toBeTruthy();
    expect(calls.some((call) => call.cmd === "pool_setup_create")).toBe(false);
  });

  it("keeps the name as it is typed, without waiting to leave the box", async () => {
    const calls = core(() => CHOSEN);
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev");
    await waitFor(() => expect(calls.some((call) => call.cmd === "pool_setup_name")).toBe(true));
  });

  it("keeps a name typed just before the tab closes, at once, and leaves no wait behind (#4823)", async () => {
    const calls = core(() => CHOSEN);
    const { unmount } = render(<PoolSetup plane="p" />);
    const box = await screen.findByRole("textbox", { name: /Name/ });
    // Only the name's wait, a setTimeout, is counted. Setting the box's value can start jsdom's
    // own focus-fixup setInterval, depending on whether the last one had gone idle yet, and
    // that interval is jsdom's, not a wait the tab left behind (#6920).
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    fireEvent.change(box, { target: { value: "dev" } });
    const kept = () => calls.filter((call) => call.cmd === "pool_setup_name");
    expect(kept()).toEqual([]);
    unmount();
    expect(kept().map((call) => call.args)).toEqual([{ draft: null, shown: null, name: "dev" }]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("tells the rest of the window a pool was made", async () => {
    let now = CHOSEN;
    const calls = core(() => now, {
      pool_setup_create: () => {
        now = MADE;
        return { breaks: [] };
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    await screen.findByRole("heading", { name: "Choose the profiles for this pool" });
    expect(calls.some((call) => call.cmd === "docker_pools")).toBe(true);
  });

  it("goes on with the pool it made, and only then", async () => {
    let now = CHOSEN;
    const calls = core(() => now, {
      pool_setup_create: () => {
        now = MADE;
        return { breaks: [] };
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    await screen.findByRole("heading", { name: "Choose the profiles for this pool" });
    // Create ends the draft and goes on with the pool itself: nothing is asked for after it.
    expect(calls.some((call) => call.cmd === "pool_setup_pool")).toBe(false);
  });

  it("names the draft shown and the name it held with each name kept, and with Create (ADR 0144)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const calls = core(() => ({ ...CHOSEN, draft: null, name: null }), {
      pool_setup_name: () => "01first",
      pool_setup_create: () => ({ breaks: [] }),
    });
    render(<PoolSetup plane="p" />);
    const box = await screen.findByRole("textbox", { name: /Name/ });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const kept = () =>
      calls.filter((call) => call.cmd === "pool_setup_name").map((call) => call.args);
    await user.type(box, "dev");
    await vi.advanceTimersByTimeAsync(2000);
    expect(kept()).toEqual([{ draft: null, shown: null, name: "dev" }]);
    await user.type(box, "-box");
    await user.click(screen.getByRole("button", { name: "Create the pool" }));
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "pool_setup_create")?.args).toMatchObject({
        draft: "01first",
        adding: { name: "dev-box" },
      }),
    );
    expect(kept().at(-1)).toEqual({ draft: "01first", shown: "dev", name: "dev-box" });
  });

  it("keeps the next name, and makes the pool, after a name that never reached purlis", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let reaches = false;
    const calls = core(() => ({ ...CHOSEN, draft: null, name: null }), {
      pool_setup_name: () => {
        if (!reaches) throw new Error("the window lost purlis");
        return "01first";
      },
      pool_setup_create: () => ({ breaks: [] }),
    });
    render(<PoolSetup plane="p" />);
    const box = await screen.findByRole("textbox", { name: /Name/ });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const kept = () =>
      calls.filter((call) => call.cmd === "pool_setup_name").map((call) => call.args);
    await user.type(box, "dev");
    await vi.advanceTimersByTimeAsync(2000);
    expect(kept()).toHaveLength(1);
    reaches = true;
    await user.type(box, "-box");
    await user.click(screen.getByRole("button", { name: "Create the pool" }));
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "pool_setup_create")?.args).toMatchObject({
        draft: "01first",
      }),
    );
    expect(kept().at(-1)).toEqual({ draft: null, shown: null, name: "dev-box" });
  });

  // What the window sent of each name, with a clock the test moves.
  const typing = async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    render(<PoolSetup plane="p" />);
    const box = await screen.findByRole("textbox", { name: /Name/ });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const create = () => user.click(screen.getByRole("button", { name: "Create the pool" }));
    return { box, user, create };
  };
  const sent = (calls: { cmd: string; args?: unknown }[], cmd: string) =>
    calls.filter((call) => call.cmd === cmd).map((call) => call.args);

  it("makes no pool from the draft another window put in this one's place, and shows that one", async () => {
    let now = { ...CHOSEN, draft: "01mine", name: "dev" };
    const calls = core(() => now, {
      pool_setup_name: () => {
        now = { ...CHOSEN, draft: "01theirs", name: "theirs" };
        throw "This setup changed since it was shown.";
      },
      pool_setup_create: () => ({ breaks: [] }),
    });
    const { box, user, create } = await typing();
    const read = () => sent(calls, "pool_setup").length;
    await user.type(box, "-box");
    const before = read();
    await create();
    expect(await screen.findByText(/Another window changed this setup/)).toBeTruthy();
    expect(sent(calls, "pool_setup_create")).toEqual([]);
    expect(sent(calls, "pool_setup_name")).toEqual([
      { draft: "01mine", shown: "dev", name: "dev-box" },
    ]);
    // Read by the press, by the refused name, and to show what is there now.
    await waitFor(() => expect(read()).toBeGreaterThanOrEqual(before + 3));
    // Checked, it is made from the one shown now.
    await create();
    await waitFor(() =>
      expect(sent(calls, "pool_setup_create")).toMatchObject([{ draft: "01theirs" }]),
    );
  });

  it("sends a name again at Create where another window's name was in its place", async () => {
    let now = { ...CHOSEN, draft: "01mine", name: "dev" };
    let moved = true;
    const calls = core(() => now, {
      pool_setup_name: () => {
        if (!moved) return "01mine";
        moved = false;
        now = { ...now, name: "theirs" };
        throw "This setup changed since it was shown.";
      },
      pool_setup_create: () => ({ breaks: [] }),
    });
    const { box, user, create } = await typing();
    await user.type(box, "-box");
    await vi.advanceTimersByTimeAsync(2000);
    expect(sent(calls, "pool_setup_name")).toHaveLength(1);
    await create();
    await waitFor(() => expect(sent(calls, "pool_setup_create")).toHaveLength(1));
    expect(sent(calls, "pool_setup_name")).toEqual([
      { draft: "01mine", shown: "dev", name: "dev-box" },
      { draft: "01mine", shown: "theirs", name: "dev-box" },
    ]);
  });

  it("sends a name again at Create where it never reached purlis", async () => {
    let reaches = false;
    const calls = core(() => ({ ...CHOSEN, draft: null, name: null }), {
      pool_setup_name: () => {
        if (!reaches) throw new Error("the window lost purlis");
        return "01first";
      },
      pool_setup_create: () => ({ breaks: [] }),
    });
    const { box, user, create } = await typing();
    await user.type(box, "dev");
    await vi.advanceTimersByTimeAsync(2000);
    expect(sent(calls, "pool_setup_name")).toHaveLength(1);
    reaches = true;
    await create();
    await waitFor(() =>
      expect(sent(calls, "pool_setup_create")).toMatchObject([{ draft: "01first" }]),
    );
    expect(sent(calls, "pool_setup_name")).toEqual([
      { draft: null, shown: null, name: "dev" },
      { draft: null, shown: null, name: "dev" },
    ]);
  });

  it("holds a second name until the first is answered, and names the draft that one started", async () => {
    const answers: ((id: string) => void)[] = [];
    const calls = core(() => ({ ...CHOSEN, draft: null, name: null }), {
      pool_setup_name: () => new Promise((answer) => answers.push(answer)),
      pool_setup_create: () => ({ breaks: [] }),
    });
    const { box, user, create } = await typing();
    await user.type(box, "dev");
    await vi.advanceTimersByTimeAsync(2000);
    await user.type(box, "-box");
    await vi.advanceTimersByTimeAsync(2000);
    expect(sent(calls, "pool_setup_name")).toEqual([{ draft: null, shown: null, name: "dev" }]);
    await create();
    answers[0]?.("01first");
    await waitFor(() =>
      expect(sent(calls, "pool_setup_name")[1]).toEqual({
        draft: "01first",
        shown: "dev",
        name: "dev-box",
      }),
    );
    expect(sent(calls, "pool_setup_create")).toEqual([]);
    answers[1]?.("01first");
    await waitFor(() =>
      expect(sent(calls, "pool_setup_create")).toMatchObject([
        { draft: "01first", adding: { name: "dev-box" } },
      ]),
    );
    expect(sent(calls, "pool_setup_name")).toHaveLength(2);
  });

  it("names a pool being set up that can't be read, and goes on with another (ADR 0144)", async () => {
    core(() => ({
      ...CHOSEN,
      not_read: [{ file: "/c/pool-drafts/a.json", why: "it is damaged" }],
    }));
    render(<PoolSetup plane="p" />);
    expect(await screen.findByText("A pool you were setting up can't be read")).toBeTruthy();
    expect(screen.getByText("/c/pool-drafts/a.json: it is damaged")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Name your pool" })).toBeTruthy();
  });

  it("keeps the name typed when the person goes back a step and returns", async () => {
    core(() => CHOSEN);
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /Name/ }), "dev");
    await userEvent.click(screen.getByRole("button", { name: /^Where chats run/ }));
    await screen.findByRole("heading", { name: "Where should your chats run?" });
    await userEvent.click(screen.getByRole("button", { name: /^Pool/ }));
    expect(await screen.findByRole("textbox", { name: /Name/ })).toHaveProperty("value", "dev");
  });

  it("resumes with the name given", async () => {
    core(() => ({ ...CHOSEN, name: "kept-name" }));
    render(<PoolSetup plane="p" />);
    expect(await screen.findByRole("textbox", { name: /Name/ })).toHaveProperty(
      "value",
      "kept-name",
    );
  });

  it("opens the official page without installing anything, and notices Docker by itself", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let now = MISSING;
    core(() => now);
    render(<PoolSetup plane="p" />);
    const open = await screen.findByRole("button", { name: "Open Docker's install page" });
    await userEvent.click(open);
    expect(mock.openUrl).toHaveBeenCalledWith("https://docs.docker.com/");
    now = READY;
    await vi.advanceTimersByTimeAsync(6000);
    expect(await screen.findByRole("button", { name: "Continue with Docker" })).toBeTruthy();
  });

  it("opens Docker's page for another machine too, and says why it is needed", async () => {
    mock.openUrl.mockClear();
    const calls = core(() => ({
      ...setup("where", [
        step("where", "Where chats run", "attention", {
          findings: ["purlis reaches Docker on another machine with Docker's own command."],
          next: action("get-docker", "Open Docker's install page", "https://docs.docker.com/"),
          other: action("use-docker", "Use this machine's Docker"),
        }),
        step("pool", "Pool", "later"),
      ]),
      kind: "remote-docker",
    }));
    render(<PoolSetup plane="p" />);
    const open = await screen.findByRole("button", { name: "Open Docker's install page" });
    expect(
      screen.getByText("purlis reaches Docker on another machine with Docker's own command."),
    ).toBeTruthy();
    await userEvent.click(open);
    expect(mock.openUrl).toHaveBeenCalledWith("https://docs.docker.com/");
    expect(calls.filter((call) => call.cmd !== "pool_setup").map((call) => call.cmd)).not.toContain(
      "pool_setup_choose_remote_docker",
    );
  });

  it("goes back to a step reached", async () => {
    core(() => CHOSEN);
    render(<PoolSetup plane="p" />);
    await screen.findByRole("heading", { name: "Name your pool" });
    await userEvent.click(screen.getByRole("button", { name: /^Where chats run/ }));
    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
  });

  it("says what went wrong where the read failed, with something to try", async () => {
    let fails = true;
    mockIPC((cmd) => {
      if (cmd !== "pool_setup") return null;
      if (fails) throw "the choices can't be read";
      return READY;
    });
    render(<PoolSetup plane="p" />);
    expect(await screen.findByText("the choices can't be read")).toBeTruthy();
    fails = false;
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByRole("button", { name: "Continue with Docker" })).toBeTruthy();
  });
});

describe("Options and See what this does (#4481)", () => {
  const typeName = async () => {
    await userEvent.type(await screen.findByRole("textbox", { name: /^Name/ }), "dev-box");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create the pool" })).toHaveProperty(
        "disabled",
        false,
      ),
    );
  };

  it("offers purlis's image as recommended and a team's own under Options", async () => {
    core(() => CHOSEN);
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Options" }));
    const ours = screen.getByRole("radio", { name: RUNS_CHATS });
    expect((ours as HTMLInputElement).checked).toBe(true);
    expect(screen.getByText("Recommended")).toBeTruthy();
    expect(screen.getByRole("radio", { name: /My team's own image/ })).toBeTruthy();
  });

  it("offers an image that builds code, with each one's size, and sends its kind (#9610)", async () => {
    const calls = core(() => CHOSEN, {
      runner_image_of_this_version: (args) =>
        (args as { kind?: string }).kind === "dev_lane"
          ? { state: "ours", image: "img@sha256:d" }
          : { state: "ours", image: "img@sha256:a" },
      pool_setup_command: () => "shown",
    });
    render(<PoolSetup plane="p" />);
    await typeName();
    await userEvent.click(screen.getByRole("button", { name: "Options" }));
    const chats = screen.getByRole("radio", { name: RUNS_CHATS });
    expect((chats as HTMLInputElement).checked).toBe(true);
    expect(screen.getByText(/About 0\.5 GB/)).toBeTruthy();
    expect(screen.getByText(/About 2 GB/)).toBeTruthy();
    await userEvent.click(screen.getByRole("radio", { name: "Runs chats and builds code" }));
    await waitFor(() => {
      const shown = calls.filter((call) => call.cmd === "pool_setup_command").pop();
      expect(shown?.args).toMatchObject({
        adding: { image: "img@sha256:d", image_kind: "dev_lane" },
      });
    });
  });

  it("offers no image that builds code where the release names none (#9610)", async () => {
    core(() => CHOSEN, {
      runner_image_of_this_version: (args) =>
        (args as { kind?: string }).kind === "dev_lane"
          ? { state: "none_named" }
          : { state: "ours", image: "img@sha256:a" },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Options" }));
    const builds = screen.getByRole("radio", { name: "Runs chats and builds code" });
    expect((builds as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText(/This release has no image that builds code/)).toBeTruthy();
  });

  it("shows the command for what the button would send", async () => {
    const calls = core(() => CHOSEN, {
      pool_setup_command: () => "purlis pool add dev-box --image img@sha256:a",
    });
    render(<PoolSetup plane="p" />);
    await typeName();
    await userEvent.click(screen.getByRole("button", { name: "See what this does" }));
    expect(await screen.findByText("purlis pool add dev-box --image img@sha256:a")).toBeTruthy();
    const asked = calls.filter((call) => call.cmd === "pool_setup_command").pop();
    expect(asked?.args).toMatchObject({ adding: { name: "dev-box", image: "img@sha256:a" } });
  });

  it("sends the button exactly what the shown command was made from", async () => {
    let now = CHOSEN;
    const calls = core(() => now, {
      pool_setup_command: () => "shown",
      pool_setup_create: () => {
        now = MADE;
        return { breaks: [] };
      },
    });
    render(<PoolSetup plane="p" />);
    await typeName();
    await userEvent.click(screen.getByRole("button", { name: "Options" }));
    await userEvent.type(screen.getByRole("textbox", { name: /^Memory/ }), "8192");
    await waitFor(() => {
      const shown = calls.filter((call) => call.cmd === "pool_setup_command").pop();
      expect(shown?.args).toMatchObject({ adding: { memory_mib: 8192 } });
    });
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    await screen.findByRole("heading", { name: "Choose the profiles for this pool" });
    const shown = calls.filter((call) => call.cmd === "pool_setup_command").pop();
    const sent = calls.find((call) => call.cmd === "pool_setup_create");
    // The shown command's pool, and this press's Start (#8489).
    expect(sent?.args).toEqual({
      ...(shown?.args as object),
      draft: null,
      start: expect.any(String),
    });
  });

  it("refuses a limit that isn't a number before anything is sent", async () => {
    const calls = core(() => CHOSEN);
    render(<PoolSetup plane="p" />);
    await typeName();
    await userEvent.click(screen.getByRole("button", { name: "Options" }));
    await userEvent.type(screen.getByRole("textbox", { name: /^Memory/ }), "lots");
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    expect(await screen.findByText("A limit under Options isn't a whole number.")).toBeTruthy();
    expect(calls.some((call) => call.cmd === "pool_setup_create")).toBe(false);
  });

  it("names a team's image, and says what it breaks with nothing made", async () => {
    const calls = core(() => CHOSEN, {
      pool_setup_create: () => ({ breaks: ["It runs as root.", "It has no HOME."] }),
    });
    render(<PoolSetup plane="p" />);
    await typeName();
    await userEvent.click(screen.getByRole("button", { name: "Options" }));
    await userEvent.click(screen.getByRole("radio", { name: /My team's own image/ }));
    await userEvent.type(
      screen.getByRole("textbox", { name: /Image, by digest/ }),
      "reg.example/r@sha256:b",
    );
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    expect(await screen.findByText("This image is missing 2 things a runner needs")).toBeTruthy();
    // Create is at the page's foot: why nothing was made is moved to, not left out of sight.
    await waitFor(() =>
      expect(document.activeElement?.textContent).toContain("This image is missing 2 things"),
    );
    const line = screen.getByRole("list", { name: "What the image is missing" });
    expect(line.textContent).toContain("It runs as root.");
    expect(calls.some((call) => call.cmd === "pool_setup_pool")).toBe(false);
    expect(calls.find((call) => call.cmd === "pool_setup_create")?.args).toMatchObject({
      adding: { image: "reg.example/r@sha256:b" },
    });
  });

  it("goes back to purlis's image from a team's that breaks the contract", async () => {
    core(() => CHOSEN, { pool_setup_create: () => ({ breaks: ["It runs as root."] }) });
    render(<PoolSetup plane="p" />);
    await typeName();
    await userEvent.click(screen.getByRole("button", { name: "Options" }));
    await userEvent.click(screen.getByRole("radio", { name: /My team's own image/ }));
    await userEvent.type(screen.getByRole("textbox", { name: /Image, by digest/ }), "r@sha256:b");
    await userEvent.click(screen.getByRole("button", { name: "Create the pool" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Use purlis's image instead" }),
    );
    expect(screen.queryByRole("list", { name: "What the image is missing" })).toBeNull();
    const ours = screen.getByRole("radio", { name: RUNS_CHATS });
    expect((ours as HTMLInputElement).checked).toBe(true);
  });

  it("notices a pool made by hand, and follows it on a press", async () => {
    let now: PoolSetupShown = {
      ...setup(
        "signins",
        [
          step("where", "Where chats run", "done"),
          step("pool", "Pool", "done", { line: "dev-box" }),
          step("signins", "Sign-ins", "current"),
        ],
        "dev-box",
      ),
      noticed: true,
    };
    const calls = core(() => now, {
      pool_setup_pool: () => {
        now = { ...now, noticed: false };
        return null;
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Pool/ }));
    expect(await screen.findByRole("heading", { name: "Your pool is ready" })).toBeTruthy();
    expect(screen.getByText("Found pool dev-box")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Continue to sign-ins" }));
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "pool_setup_pool")?.args).toEqual({
        draft: null,
        name: "dev-box",
      }),
    );
  });

  it("says a name is taken, and never takes a pool already there into its steps", async () => {
    const calls = core(() => ({ ...CHOSEN, others: ["dev-box"] }));
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /^Name/ }), "dev-box");
    expect(await screen.findByText("You already have a pool called dev-box.")).toBeTruthy();
    expect(calls.some((call) => call.cmd === "pool_setup_pool")).toBe(false);
    expect(screen.queryByRole("button", { name: /dev-box/ })).toBeNull();
  });

  it("shows a step's own commands and what running them means", async () => {
    const withCommands = setup("where", [
      step("where", "Where chats run", "current", {
        next: action("use-docker", "Continue with Docker"),
        see: { note: "It only reads.", text: "docker version" },
      }),
    ]);
    core(() => withCommands);
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: "See what this does" }));
    expect(screen.getByText("It only reads.")).toBeTruthy();
    expect(screen.getByText("docker version")).toBeTruthy();
  });
});

describe("work done elsewhere (#4481)", () => {
  it("reads again as the person comes back to the window", async () => {
    const calls = core(() => CHOSEN);
    render(<PoolSetup plane="p" />);
    await screen.findByRole("heading", { name: "Name your pool" });
    const before = calls.filter((call) => call.cmd === "pool_setup").length;
    window.dispatchEvent(new Event("focus"));
    await waitFor(() =>
      expect(calls.filter((call) => call.cmd === "pool_setup").length).toBe(before + 1),
    );
  });

  it("shows no command while a box holds what no pool could have", async () => {
    core(() => CHOSEN, {
      pool_setup_command: () => "purlis pool add dev-box --image img@sha256:a",
    });
    render(<PoolSetup plane="p" />);
    await userEvent.type(await screen.findByRole("textbox", { name: /^Name/ }), "dev-box");
    expect(await screen.findByRole("button", { name: "See what this does" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Options" }));
    await userEvent.type(screen.getByRole("textbox", { name: /^Memory/ }), "lots");
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "See what this does" })).toBeNull(),
    );
  });
});

describe("Where, on a cluster (#4492)", () => {
  const onACluster = (): PoolSetupShown => ({
    ...setup("where", [
      step("where", "Where chats run", "current", {
        findings: ["Your kubeconfig reaches a cluster through context kind-team."],
        next: action("use-cluster", "Continue with this cluster"),
        also: action("use-docker", "Use Docker on this machine instead"),
      }),
      step("check", "Check the cluster", "later"),
    ]),
    kind: "cluster",
    contexts: {
      names: ["kind-team", "prod-eu"],
      recommended: "kind-team",
      chosen: null,
      pools: [],
      joining: false,
      pinned: null,
      key_changed: false,
      signs_in: null,
      kubeconfig: "/Users/me/.kube/config",
    },
  });

  const asking = () => {
    const sent: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      sent.push({ cmd, args });
      return cmd === "pool_setup" ? onACluster() : null;
    });
    return sent;
  };

  it("keeps the recommended context's name when the person continues", async () => {
    const sent = asking();
    render(<PoolSetup plane="p" />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Continue with this cluster" }),
    );
    await waitFor(() =>
      expect(sent).toContainEqual({
        cmd: "pool_setup_choose_cluster",
        args: { context: "kind-team", kubeconfig: "/Users/me/.kube/config" },
      }),
    );
  });

  it("keeps the context picked from the file's contexts instead", async () => {
    const sent = asking();
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: /Context/ }));
    await userEvent.click(await screen.findByRole("option", { name: "prod-eu" }));
    await userEvent.click(screen.getByRole("button", { name: "Continue with this cluster" }));
    await waitFor(() =>
      expect(sent).toContainEqual({
        cmd: "pool_setup_choose_cluster",
        args: { context: "prod-eu", kubeconfig: "/Users/me/.kube/config" },
      }),
    );
  });

  it("offers This machine as the place purlis didn't recommend, as a card", async () => {
    const sent = asking();
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("radio", { name: /This machine/ }));
    await userEvent.click(
      screen.getByRole("button", { name: "Use Docker on this machine instead" }),
    );
    await waitFor(() => expect(sent.map((one) => one.cmd)).toContain("pool_setup_choose_docker"));
  });

  it("offers a Linux machine without Docker, added in place (#10266)", async () => {
    asking();
    render(<PoolSetup plane="p" />);
    await userEvent.click(
      await screen.findByRole("radio", { name: /A Linux machine without Docker/ }),
    );
    expect(screen.getByRole("textbox", { name: "The machine's address" })).toBeInTheDocument();
    // The form's own Connect is the step's one main action.
    expect(screen.getAllByRole("region", { name: "What to do next" })).toHaveLength(1);
  });

  it("offers no other place while a machine is being added, which would lose its answer", async () => {
    mockIPC((cmd) => {
      if (cmd === "pool_setup") return onACluster();
      if (cmd === "native_host_key") return { fingerprint: "SHA256:abc", algorithm: "ssh-ed25519" };
      if (cmd === "add_native_host") return new Promise(() => undefined);
      return null;
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(
      await screen.findByRole("radio", { name: /A Linux machine without Docker/ }),
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Pool name" }), "box");
    await userEvent.type(
      screen.getByRole("textbox", { name: "The machine's address" }),
      "ada@build-box",
    );
    await userEvent.click(screen.getByRole("button", { name: "Connect" }));
    const trust = await screen.findByRole("button", { name: "Trust and add" });
    expect(screen.getByRole("radio", { name: /This machine/ })).toBeEnabled();
    await userEvent.click(trust);
    await screen.findByText(/Installing purlis on build-box/);
    expect(screen.getByRole("radio", { name: /This machine/ })).toBeDisabled();
  });

  it("reads the contexts of another kubeconfig file typed, and keeps that file with the context", async () => {
    const sent: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      sent.push({ cmd, args });
      if (cmd === "cluster_contexts")
        return { kubeconfig: "/work/team.yaml", contexts: ["team-a", "team-b"], current: "team-b" };
      return cmd === "pool_setup" ? onACluster() : null;
    });
    render(<PoolSetup plane="p" />);
    const file = await screen.findByRole("textbox", { name: "Kubeconfig file" });
    await userEvent.clear(file);
    await userEvent.type(file, "/work/team.yaml");
    await waitFor(() =>
      expect(sent).toContainEqual({
        cmd: "cluster_contexts",
        args: { kubeconfig: "/work/team.yaml" },
      }),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /Context/ })).toHaveTextContent("team-b"),
    );
    await userEvent.click(screen.getByRole("button", { name: "Continue with this cluster" }));
    await waitFor(() =>
      expect(sent).toContainEqual({
        cmd: "pool_setup_choose_cluster",
        args: { context: "team-b", kubeconfig: "/work/team.yaml" },
      }),
    );
  });
});

describe("Where, on a context that signs in with a program", () => {
  const FILE = "/work/team.yaml";
  const asks = {
    id: "q1",
    context: "kind-team",
    kubeconfig: "/work/team.yaml",
    program: "/opt/bin/team-login",
    arguments: [],
    variables: [],
    server: {
      text: "https://10.0.0.1:6443",
      hidden: false,
      several: false,
      left_out: false,
      cut: false,
    },
    proxy: null,
    certificate_file: null,
    certificate: null,
    certificate_name: null,
    unencrypted: false,
    unchecked: false,
    acts_as: [],
    interactive_mode: null,
    cluster_details: null,
    changed: [],
  };
  const asking = (pool: string | null = null, signsIn: typeof asks | null = asks) => ({
    ...setup("where", [step("where", "Where chats run", "attention")], pool),
    kind: "cluster",
    contexts: {
      names: ["kind-team", "prod-eu"],
      recommended: "kind-team",
      chosen: "kind-team",
      pools: [],
      joining: false,
      pinned: null,
      key_changed: false,
      signs_in: signsIn,
      kubeconfig: FILE,
    },
  });
  const opened = (answer: () => unknown) => {
    const sent: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      sent.push({ cmd, args });
      return cmd === "pool_setup" ? answer() : null;
    });
    render(<PoolSetup plane="p" />);
    return sent;
  };

  it("asks before anything else, and reads again once the person says yes", async () => {
    let said = false;
    const sent = opened(() => asking(null, said ? null : asks));
    const yes = await screen.findByRole("button", { name: "Run this program" });
    expect(screen.getByText("/opt/bin/team-login")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Kubeconfig file" })).toBeNull();
    said = true;
    await questionSettles();
    await userEvent.click(yes);
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Run this program" })).toBeNull(),
    );
    expect(sent).toContainEqual({
      cmd: "sign_in_program_confirm",
      args: { pool: null, kubeconfig: FILE, context: "kind-team", id: "q1" },
    });
  });

  it("goes back to the file and its contexts on Choose another context", async () => {
    const sent = opened(() => asking());
    await userEvent.click(await screen.findByRole("button", { name: "Choose another context" }));
    expect(await screen.findByRole("textbox", { name: "Kubeconfig file" })).toHaveValue(FILE);
    expect(sent.some((one) => one.cmd === "sign_in_program_confirm")).toBe(false);
  });

  it("asks about a pool already made by the pool's name", async () => {
    const sent = opened(() => asking("team"));
    const run = await screen.findByRole("button", { name: "Run this program" });
    await questionSettles();
    await userEvent.click(run);
    await waitFor(() =>
      expect(sent).toContainEqual({
        cmd: "sign_in_program_confirm",
        args: { pool: "team", kubeconfig: FILE, context: "kind-team", id: "q1" },
      }),
    );
  });

  it("doesn't read again by itself while it waits for the person", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const sent = opened(() => asking());
      await screen.findByRole("button", { name: "Run this program" });
      const reads = () => sent.filter((one) => one.cmd === "pool_setup").length;
      const before = reads();
      await act(() => vi.advanceTimersByTimeAsync(60_000));
      expect(reads()).toBe(before);
    } finally {
      vi.useRealTimers();
    }
  });

  it("says why it never signs in with a context, beside the way to another", async () => {
    const why = "purlis doesn't use this kubeconfig's old way to sign in.";
    const never = asking(null, null);
    opened(() => ({
      ...never,
      steps: [step("where", "Where chats run", "attention", { findings: [why] })],
    }));
    expect(await screen.findByText(why)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Kubeconfig file" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Run this program" })).toBeNull();
  });
});

describe("Where, revisited once a cluster is chosen (#11086)", () => {
  const FILE = "/work/team.yaml";
  const chosenCluster = (pool: string | null): PoolSetupShown => ({
    ...setup(
      "install",
      [
        step("where", "Where chats run", "done", {
          line: "Your team's cluster, through context team",
        }),
        step("check", "Check the cluster", "done"),
        step("install", "Install", "current"),
      ],
      pool,
    ),
    kind: "cluster",
    contexts: {
      names: ["team", "prod-eu"],
      recommended: "prod-eu",
      chosen: "team",
      pools: [],
      joining: false,
      pinned: null,
      key_changed: false,
      signs_in: null,
      kubeconfig: FILE,
    },
  });

  const revisited = async (pool: string | null = null) => {
    const sent: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      sent.push({ cmd, args });
      if (cmd === "cluster_contexts")
        return { kubeconfig: "/work/other.yaml", contexts: ["other"], current: "other" };
      return cmd === "pool_setup" ? chosenCluster(pool) : null;
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Where chats run/ }));
    return sent;
  };
  const kept = (sent: { cmd: string }[]) =>
    sent.filter((one) => one.cmd === "pool_setup_choose_cluster");

  it("shows the kubeconfig file and context in use, and goes on without saving them again", async () => {
    const sent = await revisited();
    expect(await screen.findByRole("textbox", { name: "Kubeconfig file" })).toHaveValue(FILE);
    expect(screen.getByRole("button", { name: /Context/ })).toHaveTextContent("team");
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(kept(sent)).toEqual([]);
  });

  it("keeps another kubeconfig file typed there, once its own contexts are read", async () => {
    const sent = await revisited();
    const file = await screen.findByRole("textbox", { name: "Kubeconfig file" });
    await userEvent.clear(file);
    await userEvent.type(file, "/work/other.yaml");
    // Until then, the old file's context can't be kept with the new file.
    expect(screen.getByRole("button", { name: "Use this cluster" })).toBeDisabled();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Use this cluster" })).toBeEnabled(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Use this cluster" }));
    await waitFor(() =>
      expect(kept(sent)).toEqual([
        {
          cmd: "pool_setup_choose_cluster",
          args: { context: "other", kubeconfig: "/work/other.yaml" },
        },
      ]),
    );
  });

  it("keeps another context picked there", async () => {
    const sent = await revisited();
    await userEvent.click(await screen.findByRole("button", { name: /Context/ }));
    await userEvent.click(await screen.findByRole("option", { name: /prod-eu/ }));
    await userEvent.click(screen.getByRole("button", { name: "Use this cluster" }));
    await waitFor(() =>
      expect(kept(sent)).toEqual([
        { cmd: "pool_setup_choose_cluster", args: { context: "prod-eu", kubeconfig: FILE } },
      ]),
    );
  });

  it("shows no button of an old step until the steps are read again", async () => {
    let reads = 0;
    let answer: (shown: PoolSetupShown) => void = () => undefined;
    mockIPC((cmd) => {
      if (cmd !== "pool_setup") return null;
      reads += 1;
      if (reads === 1) return chosenCluster(null);
      return new Promise((resolve) => (answer = resolve));
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Where chats run/ }));
    await userEvent.click(await screen.findByRole("button", { name: /Context/ }));
    await userEvent.click(await screen.findByRole("option", { name: /prod-eu/ }));
    await userEvent.click(screen.getByRole("button", { name: "Use this cluster" }));
    await waitFor(() => expect(reads).toBe(2));
    expect(screen.queryByRole("heading", { name: "Install" })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Install/ })).toBeNull();
    answer(chosenCluster(null));
    expect(await screen.findByRole("heading", { name: "Install" })).toBeInTheDocument();
  });

  it("keeps what was typed when the choice is refused", async () => {
    mockIPC((cmd) => {
      if (cmd === "cluster_contexts")
        return { kubeconfig: "/work/other.yaml", contexts: ["other"], current: "other" };
      if (cmd === "pool_setup_choose_cluster")
        throw new Error("there is no kubeconfig file at /work/other.yaml");
      return cmd === "pool_setup" ? chosenCluster(null) : null;
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Where chats run/ }));
    const file = await screen.findByRole("textbox", { name: "Kubeconfig file" });
    await userEvent.clear(file);
    await userEvent.type(file, "/work/other.yaml");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Use this cluster" })).toBeEnabled(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Use this cluster" }));
    expect(await screen.findByText(/there is no kubeconfig file/)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Kubeconfig file" })).toHaveValue(
      "/work/other.yaml",
    );
  });

  it("goes back to the context in use when its file is typed again", async () => {
    await revisited();
    const file = await screen.findByRole("textbox", { name: "Kubeconfig file" });
    await userEvent.type(file, "x");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /Context/ })).toHaveTextContent("other"),
    );
    await userEvent.type(file, "{Backspace}");
    expect(screen.getByRole("button", { name: /Context/ })).toHaveTextContent("team");
    expect(screen.getByRole("button", { name: "Continue" })).toBeEnabled();
  });

  it("says which place its button changes to", async () => {
    await revisited();
    await userEvent.click(await screen.findByRole("radio", { name: /This machine/ }));
    expect(screen.getByRole("button", { name: "Use this machine" })).toBeEnabled();
    await userEvent.click(screen.getByRole("radio", { name: /Another machine with Docker/ }));
    expect(screen.getByRole("button", { name: "Use another machine" })).toBeEnabled();
  });

  it("shows the file a pool already made signs in with, changed in the pool's own settings", async () => {
    await revisited("team");
    const page = renderHook(() => usePools().page);
    expect(await screen.findByText(FILE)).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Kubeconfig file" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Change it in the pool's settings" }));
    expect(page.result.current).toMatchObject({ onSetup: false, pool: "team", tab: "settings" });
  });
});

describe("Where offers three places, always (#7191)", () => {
  const dockerReady = (): PoolSetupShown => ({
    ...setup("where", [
      step("where", "Where chats run", "current", {
        findings: ["Docker is ready."],
        next: action("use-docker", "Continue with Docker"),
        other: action("use-remote-docker", "Set up Docker on another machine"),
      }),
      step("pool", "Pool", "later"),
    ]),
  });

  it("shows the cluster card where Docker here is ready and no kubeconfig context is found", async () => {
    core(() => dockerReady());
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("radio", { name: /A Kubernetes cluster/ }));
    expect(await screen.findByRole("textbox", { name: "Kubeconfig file" })).toBeInTheDocument();
    expect(screen.getByText(/Name the kubeconfig file/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Use this cluster" })).toBeDisabled();
  });

  it("shows the cluster card where Docker is missing, so a cluster is not out of reach", async () => {
    core(() => MISSING);
    render(<PoolSetup plane="p" />);
    expect(await screen.findByRole("radio", { name: /A Kubernetes cluster/ })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /This machine/ })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Another machine with Docker/ })).toBeInTheDocument();
  });
});

describe("Sign-ins on a cluster pool not marked as the person's own (#4071, #4494)", () => {
  const signIns = (owned: boolean): PoolSetupShown => ({
    ...setup(
      "signins",
      [
        step("where", "Where chats run", "done", { line: "Your team's cluster" }),
        step("pool", "Pool", "done", { line: "team" }),
        step(
          "signins",
          "Sign-ins",
          "current",
          owned
            ? { next: action("choose-profiles", "Choose profiles") }
            : {
                findings: ["Pool team isn't marked as your own."],
                next: action("mark-as-own", "Open Settings › Pools"),
              },
        ),
      ],
      "team",
    ),
    kind: "cluster",
  });

  it("shows the pool Settings to mark it, and reads again once it is marked", async () => {
    let owned = false;
    const calls = core(() => signIns(owned), {
      docker_pools: () => ({
        pools: [],
        clusters: [
          {
            name: "team",
            context: "kind-team",
            pool: "team",
            namespace: "default",
            operator_key: `ed25519:${"0".repeat(64)}`,
            owned,
            network: {
              about: "network",
              verdict: "ok",
              title: "Network policies are enforced",
              more: "Checked from a runner 5 minutes ago.",
              took_ms: null,
              waiting_on: null,
            },
          },
        ],
      }),
      set_cluster_pool_owned: () => {
        owned = true;
        return null;
      },
    });
    render(<PoolSetup plane="p" />);
    const page = renderHook(() => usePools().page);
    await userEvent.click(await screen.findByRole("button", { name: "Open Settings › Pools" }));
    // The pool itself, on its Settings, where This is my own is.
    expect(page.result.current).toMatchObject({ onSetup: false, pool: "team", tab: "settings" });
    const before = calls.filter((call) => call.cmd === "pool_setup").length;

    // Settings › Pools' switch, as its row sends it: no focus or visibility change of the window.
    await markPoolOwned("team", true);

    await waitFor(() =>
      expect(calls.filter((call) => call.cmd === "pool_setup").length).toBeGreaterThan(before),
    );
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Open Settings › Pools" })).toBeNull(),
    );
  });
});

describe("Check again for network policies on a finished Pool step", () => {
  const shown = (title: string): PoolSetupShown => ({
    ...setup(
      "signins",
      [
        step("where", "Where chats run", "done", { line: "Your team's cluster" }),
        step("pool", "Pool", "done", {
          line: "team",
          checks: [
            {
              about: "network",
              verdict: "skip",
              title,
              more: "Press Check again.",
              took_ms: null,
              waiting_on: null,
            },
          ],
        }),
        step("signins", "Sign-ins", "current", {
          findings: ["This pool has none yet."],
          next: action("choose-profiles", "Choose profiles"),
        }),
      ],
      "team",
    ),
    kind: "cluster",
  });

  it("reads again after an answer that came during a read, which may have missed it", async () => {
    const reads: ((shown: PoolSetupShown) => void)[] = [];
    mockIPC(
      (cmd) => {
        if (cmd === "pool_setup") return new Promise((answer) => reads.push(answer));
        return null;
      },
      { shouldMockEvents: true },
    );
    render(<PoolSetup plane="p" />);
    await waitFor(() => expect(reads).toHaveLength(1));
    await act(async () => {
      await emit(POOL_NETWORK_CHECKED, null);
    });
    await act(async () => reads[0]?.(shown("Network policies not checked")));
    await waitFor(() => expect(reads).toHaveLength(2));
    await act(async () => reads[1]?.(shown("Network policies are enforced")));
    await userEvent.click(await screen.findByRole("button", { name: /^Pool/ }));
    expect(await screen.findByText("Network policies are enforced")).toBeInTheDocument();
  });

  it("stays on the step, reads it again and says why it couldn't check", async () => {
    let title = "Network policies not checked";
    core(() => shown(title), {
      check_cluster_pool_network: () => {
        title = "Network policies, read again";
        throw "the runner isn't vouched for";
      },
    });
    render(<PoolSetup plane="p" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Pool/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Check again" }));
    expect(await screen.findByText("Network policies, read again")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Couldn't check again: the runner isn't vouched for",
    );
  });
});

describe("Docker here pointing at another machine (#6268)", () => {
  const elsewhere = (prefill: PoolSetupStep["prefill"]) =>
    setup("where", [
      step("where", "Where chats run", "attention", {
        findings: ["Docker here points at an engine purlis can't tell is on this machine."],
        next: action("use-local-docker", "Use this machine's Docker"),
        other: action("use-remote-docker", "Set up Docker on another machine"),
        prefill,
      }),
      step("pool", "Pool", "later"),
    ]);

  it("offers Set up Docker on another machine, opening Connect with DOCKER_HOST's address", async () => {
    const calls = core(() => elsewhere({ route: "ssh://me@build-box", context: null }));
    render(<PoolSetup plane="p" />);
    await userEvent.click(
      await screen.findByRole("radio", { name: /Another machine with Docker/ }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Set up Docker on another machine" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_machine",
        args: { route: "ssh://me@build-box", identity: null },
      }),
    );
  });

  it("opens Connect with the current context, read again by its name", async () => {
    const calls = core(() => elsewhere({ route: "ssh://me@build-box", context: "build-box" }));
    render(<PoolSetup plane="p" />);
    await userEvent.click(
      await screen.findByRole("radio", { name: /Another machine with Docker/ }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Set up Docker on another machine" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_docker_context",
        args: { name: "build-box" },
      }),
    );
  });

  it("with nothing to fill in, opens Docker on another machine as it is", async () => {
    const calls = core(() => elsewhere(null));
    render(<PoolSetup plane="p" />);
    await userEvent.click(
      await screen.findByRole("radio", { name: /Another machine with Docker/ }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Set up Docker on another machine" }));
    await waitFor(() =>
      expect(calls.map((one) => one.cmd)).toContain("pool_setup_choose_remote_docker"),
    );
  });
});

describe("The pool's status bar (#7191)", () => {
  it("shows the pool's state once, at the top, where the core reports one", async () => {
    core(
      () =>
        ({
          ...MADE,
          pool_state: { state: "refused", reason: "the disk is full" },
        }) as PoolSetupShown,
    );
    render(<PoolSetup plane="p" />);
    expect(await screen.findByRole("region", { name: "Pool dev-box" })).toBeInTheDocument();
    expect(screen.getByText(/the pool was not added: the disk is full/)).toBeInTheDocument();
  });

  it("shows no bar where the core says nothing of the pool's state", async () => {
    core(() => MADE);
    render(<PoolSetup plane="p" />);
    await screen.findByText("Sign-ins", { selector: "[data-part='name']" });
    expect(screen.queryByRole("region", { name: "Pool dev-box" })).not.toBeInTheDocument();
  });
});
