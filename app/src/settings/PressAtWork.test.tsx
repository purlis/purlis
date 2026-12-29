// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A press in Settings is seen on the button pressed, and on no other** (#10789): it turns, keeps
 * the keyboard and is sent once, while the buttons beside it are off and keep theirs.
 */
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { createRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { HostForgeRow } from "../bindings";
import { CollectionView } from "./Collection";
import type { Driven, EntryRefusal } from "./driver";
import type { Collection, CollectionEntry, LiveSetting } from "./groups";
import { HostForge } from "./HostForge";
import { HostsTable } from "./HostsTable";
import { forgetPools } from "../pools";
import { PoolConnection } from "./PoolKept";
import { signedCommits } from "./signing";
import { TeamPolicy } from "./teamPolicy";

afterEach(() => {
  cleanup();
  clearMocks();
  forgetPools();
});

const IDS = { id: "x", labelledBy: "x-label", describedBy: "x-help" };

/** A core that answers `slow` only when told to, counting how often it was sent. */
function core(slow: string, answers: Record<string, unknown>) {
  let sent = 0;
  let answer: (what: unknown) => void = () => undefined;
  mockIPC((cmd) => {
    if (cmd !== slow) return answers[cmd] ?? null;
    sent += 1;
    return new Promise((done) => {
      answer = done;
    });
  });
  return { sent: () => sent, answer: (what: unknown) => act(async () => answer(what)) };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });

/** `pressed` is the only button at work, turning and with the keyboard; `beside` are off. */
async function atWork(pressed: HTMLElement, ...beside: HTMLElement[]) {
  await waitFor(() => expect(pressed.querySelector(".spinning")).not.toBeNull());
  expect(pressed).toHaveFocus();
  expect(pressed).not.toBeDisabled();
  expect(document.querySelectorAll('button[aria-busy="true"]')).toHaveLength(1);
  for (const one of beside) {
    expect(one).toHaveAttribute("aria-disabled", "true");
    expect(one).not.toHaveAttribute("aria-busy");
  }
  await userEvent.click(pressed);
}

describe("a press in Settings", () => {
  it("answers the team's sandbox off", async () => {
    const off = { commit: "0123456", author: "Ada", said: "Off.", answer: null };
    const state = { on: true, never: [], presets: [], persona_hosts: [], team_off: off };
    const { sent, answer } = core("answer_team_sandbox_off", { sandbox_state: state });
    render(<TeamPolicy plane="/p" ids={IDS} />);
    const keep = await screen.findByRole("button", { name: "Keep it on for me" });
    await userEvent.click(keep);
    await atWork(keep, button("Accept"));
    expect(sent()).toBe(1);
    await answer({ ...state, team_off: { ...off, answer: false } });
    await waitFor(() => expect(button("Accept")).not.toHaveAttribute("aria-disabled"));
  });

  it("confirms one host of a table of them", async () => {
    let done: () => void = () => undefined;
    const confirm = vi.fn();
    const host = (name: string): CollectionEntry => ({
      id: name,
      label: name,
      host: name,
      settings: [],
      confirm: true,
      status: "waiting",
    });
    const table = (busy: boolean) => (
      <HostsTable
        label="Your hosts"
        entries={[host("a.dev"), host("b.dev")]}
        busy={busy}
        onConfirm={(entry) => {
          confirm(entry.host);
          return new Promise<void>((settle) => {
            done = settle;
          });
        }}
        onRemove={vi.fn()}
        onConfirmAll={vi.fn()}
        onRemoveAll={vi.fn()}
        onAdd={vi.fn()}
        addRef={createRef()}
      />
    );
    const { rerender } = render(table(false));
    const mine = await screen.findByRole("button", { name: "Confirm a.dev" });
    await userEvent.click(mine);
    rerender(table(true));
    await atWork(mine, button("Confirm b.dev"), button("Remove a.dev"), button(/^Confirm all/));
    expect(confirm).toHaveBeenCalledTimes(1);
    await act(async () => done());
  });

  it("revokes a machine's token for a forge", async () => {
    const row = {
      kind: "github",
      host: "github.com",
      repos: ["acme/app"],
      held: ["acme/app"],
      create_at: "https://github.com/x",
    } as unknown as HostForgeRow;
    const { answer } = core("revoke_native_host_forge_token", { native_host_forge: [row] });
    render(<HostForge pool="box" plane="/p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Revoke token: github.com" }));
    const asked = await screen.findByRole("alertdialog");
    const yes = within(asked).getByRole("button", { name: "Revoke token" });
    await waitFor(() => expect(yes).toBeEnabled());
    await userEvent.click(yes);
    // The dialog closes, and the row's own button says it.
    await waitFor(() =>
      expect(button(/^Revoke token: github.com/).querySelector(".spinning")).not.toBeNull(),
    );
    expect(document.querySelectorAll('button[aria-busy="true"]')).toHaveLength(1);
    await answer([row]);
  });

  it("replaces the signing key", async () => {
    const { sent } = core("signing_replace_key", {
      signing_state: { on: true, title: "purlis", accounts: [] },
      signing_accounts_keys: [],
    });
    function Card() {
      const { control } = (signedCommits as LiveSetting).useControl();
      return <>{control({ id: "signing", labelledBy: "signing-label" })}</>;
    }
    render(<Card />);
    const replace = await screen.findByRole("button", { name: "Replace key" });
    await userEvent.click(replace);
    await atWork(replace, button("Remove signing…"));
    expect(sent()).toBe(1);
  });

  it("checks a pool's machine, and says Checking… meanwhile", async () => {
    const { sent, answer } = core("pool_connection_meet", {
      pool_connection: {
        route: "ssh://me@lab",
        identity: null,
        ca: null,
        cert: null,
        key: null,
        key_vault: null,
        key_name: null,
        context: "lab",
      },
    });
    render(<PoolConnection pool="work" host="lab" plane="p" />);
    const check = await screen.findByRole("button", { name: "Check this machine" });
    await userEvent.click(check);
    await atWork(check, button("Stop comparing with lab"));
    expect(check).toHaveAccessibleName("Checking…");
    expect(sent()).toBe(1);
    await answer({ state: "not_met", why: "It did not answer." });
    expect(await screen.findByText(/It did not answer/)).toBeInTheDocument();
    expect(check).toHaveAccessibleName("Check this machine");
  });

  it("says why a pool's machine was not checked when the call itself fails, and stops turning", async () => {
    const at = { route: "ssh://me@lab", identity: null, ca: null, cert: null, key: null };
    mockIPC((cmd) => {
      if (cmd === "pool_connection")
        return { ...at, key_vault: null, key_name: null, context: "lab" };
      if (cmd === "pool_connection_meet") throw new Error("the core went away");
      return null;
    });
    render(<PoolConnection pool="work" host="lab" plane="p" />);
    const check = await screen.findByRole("button", { name: "Check this machine" });
    await userEvent.click(check);
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
    expect(check).not.toHaveAttribute("aria-busy");
    expect(button("Stop comparing with lab")).not.toHaveAttribute("aria-disabled");
  });

  it("says why a signing key was not replaced when the call itself fails, and stops turning", async () => {
    mockIPC((cmd) => {
      if (cmd === "signing_state") return { on: true, title: "purlis", accounts: [] };
      if (cmd === "signing_accounts_keys") return [];
      if (cmd === "signing_replace_key") throw new Error("the core went away");
      return null;
    });
    function Card() {
      const { control } = (signedCommits as LiveSetting).useControl();
      return <>{control({ id: "signing", labelledBy: "signing-label" })}</>;
    }
    render(<Card />);
    const replace = await screen.findByRole("button", { name: "Replace key" });
    await userEvent.click(replace);
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
    expect(replace).not.toHaveAttribute("aria-busy");
    expect(button("Remove signing…")).not.toHaveAttribute("aria-disabled");
  });
});

describe("a collection's forms in Settings (#10789)", () => {
  const ENTRY: CollectionEntry = { id: "a", label: "alpha", name: "alpha", settings: [] };
  const COLLECTION: Collection = {
    name: "profiles",
    noun: "profile",
    base: null,
    entries: [ENTRY],
    fields: [{ field: "name", label: "Name", kind: "text", help: "" }],
    renames: true,
  };
  /** The collection, whose every send is `entry`'s to answer. */
  function shown(entry: () => Promise<EntryRefusal | undefined>) {
    const sent = vi.fn(entry);
    const driver = { entry: sent, pending: {}, refused: {} } as unknown as Driven<unknown>;
    render(
      <CollectionView
        id="profiles"
        collection={COLLECTION}
        settings={[]}
        driver={driver}
        row={() => null}
        onGo={vi.fn()}
        reachable={() => true}
      />,
    );
    return sent;
  }
  const FORMS = [
    ["Add profile", "Name", "Add profile"],
    ["Rename", "New name", "Rename"],
  ] as const;

  it.each(FORMS)("%s is sent once, though Enter is pressed twice", async (opens, field, sends) => {
    const sent = shown(() => new Promise(() => undefined));
    await userEvent.click(button(new RegExp(`^${opens}`)));
    const form = screen.getByRole("form");
    await userEvent.type(within(form).getByLabelText(field), "beta{Enter}{Enter}");
    expect(sent).toHaveBeenCalledTimes(1);
    const send = within(form).getByRole("button", { name: new RegExp(`^${sends}`) });
    await waitFor(() => expect(send.querySelector(".spinning")).not.toBeNull());
    await userEvent.type(within(form).getByLabelText(field), "{Enter}");
    expect(sent).toHaveBeenCalledTimes(1);
  });

  it.each(FORMS)(
    "%s says why a send failed, and can be sent again",
    async (opens, field, sends) => {
      const sent = shown(() => Promise.reject(new Error("the core went away")));
      await userEvent.click(button(new RegExp(`^${opens}`)));
      const form = screen.getByRole("form");
      await userEvent.type(within(form).getByLabelText(field), "beta{Enter}");
      expect((await screen.findAllByText(/the core went away/)).length).toBeGreaterThan(0);
      const send = within(form).getByRole("button", { name: new RegExp(`^${sends}`) });
      expect(send).not.toHaveAttribute("aria-busy");
      await userEvent.click(send);
      expect(sent).toHaveBeenCalledTimes(2);
    },
  );
});
