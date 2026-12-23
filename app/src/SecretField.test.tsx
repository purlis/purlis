// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A field that names a vault entry** (`SecretField.tsx`, #3186; spec #1221, story 36): a picker
 * of the person's entries, vault by vault, with New secret… last; a pasted literal is refused,
 * pointing to the vault, and never said back. Every name and value here is a stand-in.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { useState } from "react";
import { SecretField } from "./SecretField";
import { SETTINGS_ACTION, type SettingsActionAsk } from "./settings/links";
import { SettingRow } from "./settings/components";
import { ENTRIES } from "./secretAsk.testkit";
import type { VaultEntry } from "./VaultEntryPicker";
import { offeredIn, pickIn, selectNamed } from "./ui/select/select.testkit";

afterEach(() => {
  cleanup();
  clearMocks();
});

const LITERAL = "stand-in-literal-3186";

function core(more: Record<string, (args: unknown) => unknown> = {}) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd in more) return more[cmd]?.(args);
    if (cmd === "vault_entries") return ENTRIES;
    return null;
  });
  return calls;
}

function Drawn({
  required,
  start,
  onPick,
  onLeave,
}: {
  required?: boolean;
  start?: VaultEntry;
  onPick?: (to: VaultEntry | undefined) => void;
  onLeave?: () => void;
}) {
  const [picked, setPicked] = useState(start);
  return (
    <SettingRow
      label="Token"
      grouped
      control={(ids) => (
        <SecretField
          ids={ids}
          plane="p"
          required={required}
          picked={picked}
          onLeave={onLeave}
          onPick={(to) => {
            setPicked(to);
            onPick?.(to);
          }}
        />
      )}
    />
  );
}

const field = () => selectNamed("Token");

/** Pastes `text` where the keyboard is, answering whether the paste was let through. */
const paste = (on: Element, text: string) =>
  fireEvent.paste(on, { clipboardData: { getData: () => text } });

describe("a field that names a vault entry", () => {
  it("offers every vault's entries, with New secret… last, and names the one picked", async () => {
    core();
    const onPick = vi.fn();
    render(<Drawn onPick={onPick} />);

    await userEvent.click(field());
    await screen.findByRole("option", { name: "GITHUB_TOKEN" });
    await userEvent.keyboard("{Escape}");
    const offered = await offeredIn(field());
    expect(offered).toEqual([...ENTRIES.flatMap((one) => one.keys), "New secret…"]);

    await pickIn(field(), "GITHUB_TOKEN");
    expect(onPick).toHaveBeenLastCalledWith({ vault: "team", key: "GITHUB_TOKEN" });
    expect(field()).toHaveTextContent("GITHUB_TOKEN");
  });

  it("reads no vault until it is opened, and shows the entry it holds meanwhile", async () => {
    const calls = core();
    render(<Drawn start={{ vault: "team", key: "GITHUB_TOKEN" }} />);
    expect(field()).toHaveTextContent("GITHUB_TOKEN");
    expect(calls.filter((one) => one.cmd === "vault_entries")).toEqual([]);

    await userEvent.click(field());
    await waitFor(() => expect(calls.some((one) => one.cmd === "vault_entries")).toBe(true));
  });

  it("can be emptied again", async () => {
    core();
    const onPick = vi.fn();
    render(<Drawn start={{ vault: "team", key: "GITHUB_TOKEN" }} onPick={onPick} />);
    await pickIn(field(), "None");
    expect(onPick).toHaveBeenLastCalledWith(undefined);
  });

  it("offers no None where an entry is needed", async () => {
    core();
    render(<Drawn required start={{ vault: "team", key: "GITHUB_TOKEN" }} />);
    expect(await offeredIn(field())).not.toContain("None");
  });

  it("takes nothing typed at it while closed, and no arrow picks or makes one", async () => {
    core();
    const onPick = vi.fn();
    render(<Drawn start={{ vault: "team", key: "GITHUB_TOKEN" }} onPick={onPick} />);
    await userEvent.click(field());
    await screen.findByRole("option", { name: "SENTRY_DSN" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    await waitFor(() => expect(field()).toHaveFocus());

    await userEvent.keyboard("New{ArrowRight}{ArrowRight}{ArrowLeft}{ArrowLeft}s");

    expect(onPick).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
    // Down still opens the list.
    await userEvent.keyboard("{ArrowDown}");
    expect(await screen.findByRole("option", { name: "SENTRY_DSN" })).toBeVisible();
  });

  it("reads the vaults again each time it opens", async () => {
    let answer: unknown = [{ vault: "team", keys: [], unlisted: "op is not signed in" }];
    core({ vault_entries: () => answer });
    render(<Drawn />);
    await userEvent.click(field());
    await screen.findByRole("option", { name: "Its keys could not be listed" });
    await userEvent.keyboard("{Escape}");
    answer = [{ vault: "team", keys: ["GITHUB_TOKEN"] }];
    await userEvent.click(field());
    expect(await screen.findByRole("option", { name: "GITHUB_TOKEN" })).toBeVisible();
  });

  it("says why the entries could not be listed", async () => {
    core({
      vault_entries: () => {
        throw "the vaults registry could not be read";
      },
    });
    render(<Drawn />);
    await userEvent.click(field());
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByText(/the vaults registry could not be read/)).toBeVisible();
  });
});

describe("a vault whose keys could not be listed", () => {
  it("still says why beside the entry the field holds in it", async () => {
    core({ vault_entries: () => [{ vault: "team", keys: [], unlisted: "op is not signed in" }] });
    render(<Drawn start={{ vault: "team", key: "GITHUB_TOKEN" }} />);
    await userEvent.click(field());
    const row = await screen.findByRole("option", { name: "Its keys could not be listed" });
    expect(row).toHaveAccessibleDescription("op is not signed in");
    expect(screen.getByRole("option", { name: "GITHUB_TOKEN" })).toBeVisible();
  });
});

describe("a pasted literal", () => {
  it("is refused on the field, linking to the vault, and is never said back or kept", async () => {
    core();
    const onPick = vi.fn();
    const onLeave = vi.fn();
    const asked: SettingsActionAsk[] = [];
    const hear = (event: Event) => asked.push((event as CustomEvent<SettingsActionAsk>).detail);
    window.addEventListener(SETTINGS_ACTION, hear);
    render(<Drawn onPick={onPick} onLeave={onLeave} />);

    expect(paste(field(), LITERAL)).toBe(false);

    const why = await screen.findByRole("alert");
    expect(why).toHaveTextContent(/never holds a secret itself/);
    // Its words are the field's own description too, where the picker is marked refused.
    expect(field()).toHaveAccessibleDescription(/never holds a secret itself/);
    expect(document.body.innerHTML).not.toContain(LITERAL);
    expect(onPick).not.toHaveBeenCalled();

    await userEvent.click(await screen.findByRole("button", { name: "Open vault…" }));
    await waitFor(() => expect(asked).toEqual([{ plane: "p", action: "vault.pick" }]));
    expect(onLeave).toHaveBeenCalledOnce();
    window.removeEventListener(SETTINGS_ACTION, hear);
  });

  it("is refused in the picker's filter, which closes so the reason is seen", async () => {
    core();
    render(<Drawn />);
    await userEvent.click(field());
    await screen.findByRole("option", { name: "GITHUB_TOKEN" });

    expect(paste(screen.getByRole("textbox", { name: "Filter" }), LITERAL)).toBe(false);

    expect(await screen.findByRole("alert")).toHaveTextContent(/never holds a secret itself/);
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
  });

  it("links to the vault of the entry the field holds, and goes once an entry is picked", async () => {
    core();
    const asked: SettingsActionAsk[] = [];
    const hear = (event: Event) => asked.push((event as CustomEvent<SettingsActionAsk>).detail);
    window.addEventListener(SETTINGS_ACTION, hear);
    render(<Drawn start={{ vault: "team", key: "GITHUB_TOKEN" }} />);
    paste(field(), LITERAL);
    await userEvent.click(await screen.findByRole("button", { name: "Open vault team" }));
    await waitFor(() => expect(asked).toEqual([{ plane: "p", action: "vault.open:team" }]));
    window.removeEventListener(SETTINGS_ACTION, hear);

    await userEvent.click(field());
    await userEvent.click(await screen.findByRole("option", { name: "SENTRY_DSN" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("links to New vault… where the project has none, before the list was ever opened", async () => {
    core({ vault_entries: () => [] });
    render(<Drawn />);
    paste(field(), LITERAL);
    expect(await screen.findByRole("button", { name: "New vault…" })).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent(/never holds a secret itself/);
    expect(screen.queryByRole("button", { name: "Open vault…" })).toBeNull();
  });

  it("is no literal when it names an entry, before the list was ever opened", async () => {
    core();
    const onPick = vi.fn();
    render(<Drawn onPick={onPick} />);
    paste(field(), "vault:team/GITHUB_TOKEN");
    await waitFor(() =>
      expect(onPick).toHaveBeenLastCalledWith({ vault: "team", key: "GITHUB_TOKEN" }),
    );
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("is no literal when it names an entry listed: a key filters, and vault:<vault>/<key> picks", async () => {
    core();
    const onPick = vi.fn();
    render(<Drawn onPick={onPick} />);
    await userEvent.click(field());
    await screen.findByRole("option", { name: "GITHUB_TOKEN" });
    const filter = screen.getByRole("textbox", { name: "Filter" });

    expect(paste(filter, "GITHUB_TOKEN")).toBe(true);
    expect(screen.queryByRole("alert")).toBeNull();

    expect(paste(filter, "vault:team/GITHUB_TOKEN")).toBe(false);
    expect(onPick).toHaveBeenLastCalledWith({ vault: "team", key: "GITHUB_TOKEN" });
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("New secret…", () => {
  it("creates the entry in the vault chosen, and the field names it", async () => {
    const calls = core({ vault_secret_add: () => ({ name: "team", secrets: [] }) });
    const onPick = vi.fn();
    render(<Drawn onPick={onPick} />);
    await userEvent.click(field());
    await userEvent.click(await screen.findByRole("option", { name: "New secret…" }));

    const dialog = await screen.findByRole("dialog", { name: "New secret" });
    await pickIn(selectNamed("Vault", dialog), "team");
    await userEvent.type(within(dialog).getByLabelText("Name"), "SOURCE_TOKEN");
    await userEvent.type(within(dialog).getByLabelText("Value"), LITERAL);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add secret" }));

    await waitFor(() =>
      expect(onPick).toHaveBeenLastCalledWith({ vault: "team", key: "SOURCE_TOKEN" }),
    );
    expect(calls.find((one) => one.cmd === "vault_secret_add")?.args).toEqual({
      plane: "p",
      vault: "team",
      key: "SOURCE_TOKEN",
      value: LITERAL,
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(field()).toHaveTextContent("SOURCE_TOKEN");
    expect(document.body.innerHTML).not.toContain(LITERAL);
  });

  it("is found by its words and pressed from the keyboard, the first time it is opened", async () => {
    core();
    render(<Drawn />);
    await userEvent.tab();
    expect(field()).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    // The vaults are read after the list opens, under the row that is there already.
    await screen.findByRole("option", { name: "SENTRY_DSN" });
    await userEvent.keyboard("new secret");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    await userEvent.keyboard("{ArrowDown}{Enter}");

    const dialog = await screen.findByRole("dialog", { name: "New secret" });
    expect(screen.queryByRole("listbox")).toBeNull();
    await waitFor(() => expect(dialog).toContainElement(document.activeElement as HTMLElement));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(field()).toHaveFocus());
  });

  it("keeps the field as it was when the vault refuses, saying why in the dialog", async () => {
    core({
      vault_secret_add: () => {
        throw "team already holds SOURCE_TOKEN";
      },
    });
    const onPick = vi.fn();
    render(<Drawn onPick={onPick} />);
    await userEvent.click(field());
    await userEvent.click(await screen.findByRole("option", { name: "New secret…" }));
    const dialog = await screen.findByRole("dialog", { name: "New secret" });
    await userEvent.type(within(dialog).getByLabelText("Name"), "SOURCE_TOKEN");
    await userEvent.type(within(dialog).getByLabelText("Value"), LITERAL);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add secret" }));

    expect(await within(dialog).findByText("team already holds SOURCE_TOKEN")).toBeVisible();
    expect(onPick).not.toHaveBeenCalled();
  });

  it("is out of reach while the project has no vault, saying how one is made", async () => {
    core({ vault_entries: () => [] });
    render(<Drawn />);
    await userEvent.click(field());
    const row = await screen.findByRole("option", { name: "New secret…" });
    await waitFor(() => expect(row).toHaveAttribute("aria-disabled", "true"));
    expect(row).toHaveAccessibleDescription(/no vault yet/);
  });
});
