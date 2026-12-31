// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **The program a context signs in with, asked about before anything runs on it.** */
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SignInProgram as Asked } from "../bindings";
import { SignInProgram } from "./SignInProgram";

const ASKS: Asked = {
  id: "q1",
  context: "kind-team",
  program: "/opt/homebrew/bin/team-login",
  arguments: [
    { text: "get-token", hidden: false },
    { text: "--client-secret", hidden: false },
    { text: "", hidden: true },
    { text: "--password=", hidden: true },
  ],
  variables: [
    { name: "PATH", value: { text: "/opt/tools", hidden: false } },
    { name: "TEAM_TOKEN", value: { text: "", hidden: true } },
  ],
  server: "https://10.0.0.1:6443",
  proxy: null,
  certificate: "/etc/team/ca.pem",
  certificate_name: null,
  unchecked: false,
  changed: [],
};
const OF = { pool: null, kubeconfig: "/work/team.yaml", context: "kind-team" };

let sent: { cmd: string; args: unknown }[];
const asked = (asks: Asked = ASKS, answers: (cmd: string) => unknown = () => null) => {
  sent = [];
  mockIPC((cmd, args) => {
    sent.push({ cmd, args });
    return answers(cmd);
  });
  const onAnswered = vi.fn();
  const onAnother = vi.fn();
  render(<SignInProgram asks={asks} of={OF} onAnswered={onAnswered} onAnother={onAnother} />);
  return { onAnswered, onAnother };
};
const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("The question about a context's sign-in program", () => {
  it("shows the program, what it is handed and how the cluster is reached", () => {
    asked();
    expect(
      screen.getByRole("heading", { name: "kind-team signs in with a program" }),
    ).toBeInTheDocument();
    for (const said of [
      "/opt/homebrew/bin/team-login",
      "get-token",
      "PATH=/opt/tools",
      "https://10.0.0.1:6443",
      "/etc/team/ca.pem",
    ])
      expect(screen.getByText(said)).toBeInTheDocument();
    expect(screen.queryByText("Proxy")).toBeNull();
    expect(screen.queryByText("Certificate name")).toBeNull();
    expect(screen.getAllByText("value not shown")).toHaveLength(3);
    expect(sent).toEqual([]);
  });

  it("never opens with the keyboard on Run this program", () => {
    asked();
    expect(screen.getByRole("button", { name: "Run this program" })).not.toHaveFocus();
  });

  it("tells the core yes to the question shown, then reads again", async () => {
    const { onAnswered } = asked();
    await press("Run this program");
    await waitFor(() => expect(onAnswered).toHaveBeenCalledWith(true));
    expect(sent).toEqual([{ cmd: "sign_in_program_confirm", args: { ...OF, id: "q1" } }]);
  });

  it("says why a yes wasn't kept, and reads again", async () => {
    const { onAnswered } = asked(ASKS, () => {
      throw new Error("the kubeconfig changed since you were shown this");
    });
    await press("Run this program");
    expect(
      await screen.findByText(/the kubeconfig changed since you were shown this/),
    ).toBeInTheDocument();
    expect(onAnswered).toHaveBeenCalledWith(false);
  });

  it("asks for one hidden value on Show, and lets go of it on Hide", async () => {
    asked(ASKS, (cmd) => (cmd === "sign_in_program_value" ? "opened-up" : null));
    await press("Show the value of --client-secret");
    expect(await screen.findByText("opened-up")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        cmd: "sign_in_program_value",
        args: { ...OF, id: "q1", variable: false, at: 2 },
      },
    ]);
    await press("Hide the value of --client-secret");
    expect(screen.queryByText("opened-up")).toBeNull();
    await press("Show the value of TEAM_TOKEN");
    expect(await screen.findByText("opened-up")).toBeInTheDocument();
    expect(sent[1]?.args).toEqual({ ...OF, id: "q1", variable: true, at: 1 });
  });

  it("names what changed since the last yes", () => {
    asked({ ...ASKS, changed: ["arguments", "proxy", "certificate-name"] });
    expect(
      screen.getByRole("heading", { name: "kind-team's sign-in changed" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "These changed since you last said yes: arguments, proxy, certificate name. Check them before purlis signs in again.",
      ),
    ).toBeInTheDocument();
  });

  it("warns where the server's certificate isn't checked", () => {
    asked({ ...ASKS, unchecked: true });
    expect(screen.getByText(/doesn't check the server's certificate/)).toBeInTheDocument();
  });

  it("goes to another context without a yes", async () => {
    const { onAnother } = asked();
    await press("Choose another context");
    expect(onAnother).toHaveBeenCalledOnce();
    expect(sent).toEqual([]);
  });

  it("reads each row's label with its value", () => {
    asked();
    const facts = screen.getByLabelText("What it runs and reaches");
    expect(within(facts).getByText("Program").nextSibling).toHaveTextContent(ASKS.program);
  });
});
