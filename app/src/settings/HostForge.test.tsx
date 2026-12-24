// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **The forge tokens a machine without Docker holds** (#10267), the core faked at its command
 *  boundary. */
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import type { HostForgeRow } from "../bindings";
import { forgetPools } from "../pools";
import { HostForge } from "./HostForge";

const GITHUB: HostForgeRow = {
  kind: "github",
  title: "GitHub",
  host: "github.com",
  repos: ["acme/app", "acme/web"],
  held: null,
  create_at: "https://github.com/settings/personal-access-tokens/new",
  tokens_at: "https://github.com/settings/personal-access-tokens",
};
/** Worth nothing, and of no token's shape. */
const PASTED = "pasted-in-a-test";

type Call = { cmd: string; args: unknown };

function core(answers: Record<string, () => unknown>) {
  const calls: Call[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    return answers[cmd]?.() ?? null;
  });
  return { sent: (cmd: string) => calls.filter((one) => one.cmd === cmd) };
}

const refuses = (why: string) => () => {
  throw why;
};

afterEach(() => {
  cleanup();
  clearMocks();
  forgetPools();
});

/** Presses Revoke… on github.com's line, and agrees. */
async function revoke() {
  await userEvent.click(await screen.findByRole("button", { name: "Revoke token: github.com" }));
  const asked = await screen.findByRole("alertdialog", {
    name: "Revoke the token for github.com?",
  });
  const yes = within(asked).getByRole("button", { name: "Revoke token" });
  await waitFor(() => expect(yes).toBeEnabled());
  return { asked, agree: () => userEvent.click(yes) };
}

describe("the forge tokens a machine without Docker holds (#10267)", () => {
  it("asks no machine while no project is open", () => {
    const { sent } = core({});
    render(<HostForge pool="box" plane={undefined} />);
    expect(screen.getByText(/Open a project to give this machine a token/)).toBeInTheDocument();
    expect(sent("native_host_forge")).toEqual([]);
  });

  it("gives the token once, and leaves it nowhere on the page", async () => {
    const { sent } = core({
      native_host_forge: () => [GITHUB],
      give_native_host_forge_token: () => ({
        rows: [{ ...GITHUB, held: ["acme/app"] }],
        left_out: [{ path: "acme/web", why: "the forge has no such repo for this token" }],
      }),
    });
    render(<HostForge pool="box" plane="/p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Give a token: github.com" }));
    const dialog = await screen.findByRole("dialog", { name: "Give box a token for github.com" });
    await userEvent.type(within(dialog).getByLabelText("Token"), PASTED);
    await userEvent.click(within(dialog).getByRole("button", { name: "Give token" }));

    await screen.findByText("Chats reach acme/app from the machine itself.");
    expect(sent("give_native_host_forge_token").map((one) => one.args)).toEqual([
      { pool: "box", open: { plane: "/p" }, kind: "github", host: "github.com", token: PASTED },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByText("the forge has no such repo for this token")).toBeInTheDocument();
    expect(screen.getByText(/^Not acme\/web: the token does not cover it/)).toBeInTheDocument();
    expect(document.documentElement.outerHTML).not.toContain(PASTED);
  });

  it("says why a token was refused, with its box empty and the keyboard in it", async () => {
    core({
      native_host_forge: () => [GITHUB],
      give_native_host_forge_token: refuses("purlis takes no classic token here"),
    });
    render(<HostForge pool="box" plane="/p" />);
    await userEvent.click(await screen.findByRole("button", { name: "Give a token: github.com" }));
    const token = await screen.findByLabelText("Token");
    await userEvent.type(token, PASTED);
    await userEvent.keyboard("{Enter}");

    expect(await screen.findByText("purlis takes no classic token here")).toBeInTheDocument();
    expect(token).toHaveValue("");
    await waitFor(() => expect(token).toHaveFocus());
  });

  it("revokes only once the person agrees, told that pushes there stop at once", async () => {
    const { sent } = core({
      native_host_forge: () => [{ ...GITHUB, held: ["acme/app", "acme/web"] }],
      revoke_native_host_forge_token: () => [GITHUB],
    });
    render(<HostForge pool="box" plane="/p" />);
    const { asked, agree } = await revoke();
    expect(within(asked).getByText(/stop at once/)).toBeInTheDocument();
    expect(sent("revoke_native_host_forge_token")).toEqual([]);
    await agree();

    await screen.findByText(/^No token here/);
    expect(sent("revoke_native_host_forge_token")[0]?.args).toEqual({
      pool: "box",
      open: { plane: "/p" },
      host: "github.com",
    });
  });

  it("says where to delete a token the machine did not say it let go of", async () => {
    const { sent } = core({
      native_host_forge: () => [{ ...GITHUB, held: ["acme/app"] }],
      revoke_native_host_forge_token: refuses("build-box did not answer."),
    });
    render(<HostForge pool="box" plane="/p" />);
    const { agree } = await revoke();
    await agree();

    expect(await screen.findByText("build-box did not answer.")).toBeInTheDocument();
    expect(screen.getByText("Chats reach acme/app from the machine itself.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Open your tokens on github.com" }));
    expect(sent("plugin:opener|open_url")[0]?.args).toMatchObject({ url: GITHUB.tokens_at });

    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText("build-box did not answer.")).not.toBeInTheDocument();
  });

  it("says why the machine could not be asked, and asks again", async () => {
    let up = false;
    core({
      native_host_forge: () => (up ? [GITHUB] : refuses("build-box did not answer.")()),
    });
    render(<HostForge pool="box" plane="/p" />);
    await screen.findByText("build-box did not answer.");
    up = true;
    await userEvent.click(screen.getByRole("button", { name: "Check tokens again" }));
    expect(await screen.findByText("github.com")).toBeInTheDocument();
  });
});
