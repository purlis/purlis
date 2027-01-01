// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **The program a context signs in with, asked about before anything runs on it.** */
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { questionSettles } from "../approvePlane.testkit";
import type { SignInProgram as Asked } from "../bindings";
import { SignInProgram } from "./SignInProgram";

const ASKS: Asked = {
  id: "q1",
  context: "kind-team",
  kubeconfig: "/work/team.yaml",
  program: "/opt/homebrew/bin/team-login",
  arguments: [
    { text: "get-token", hidden: false, several: false, left_out: false, cut: false },
    { text: "--client-secret", hidden: false, several: false, left_out: false, cut: false },
    { text: "", hidden: true, several: false, left_out: false, cut: false },
    { text: "--password=", hidden: true, several: false, left_out: false, cut: false },
  ],
  variables: [
    {
      name: "PATH",
      value: { text: "/opt/tools", hidden: false, several: false, left_out: false, cut: false },
    },
    {
      name: "TEAM_TOKEN",
      value: { text: "", hidden: true, several: false, left_out: false, cut: false },
    },
  ],
  server: {
    text: "https://10.0.0.1:6443",
    hidden: false,
    several: false,
    left_out: false,
    cut: false,
  },
  proxy: null,
  certificate_file: "/etc/team/ca.pem",
  certificate: null,
  certificate_name: null,
  unencrypted: false,
  unchecked: false,
  acts_as: [],
  interactive_mode: null,
  cluster_details: null,
  changed: [],
};
const OF = { pool: null, kubeconfig: "/work/team.yaml", context: "kind-team" };

const shown = (text: string, left_out = false) => ({
  text,
  hidden: false,
  several: false,
  left_out,
  cut: false,
});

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
    await questionSettles();
    await press("Run this program");
    await waitFor(() => expect(onAnswered).toHaveBeenCalledWith(true));
    expect(sent).toEqual([{ cmd: "sign_in_program_confirm", args: { ...OF, id: "q1" } }]);
  });

  it("runs nothing on a press right as it is drawn, and says so", async () => {
    asked();
    await press("Run this program");
    expect(screen.getByText(/drawn or moved just now, so nothing ran/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    await questionSettles();
    await press("Run this program");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(screen.queryByText(/drawn or moved just now/)).toBeNull();
  });

  it("says why a yes wasn't kept, and reads again", async () => {
    const { onAnswered } = asked(ASKS, () => {
      throw new Error("the kubeconfig changed since you were shown this");
    });
    await questionSettles();
    await press("Run this program");
    expect(
      await screen.findByText(/the kubeconfig changed since you were shown this/),
    ).toBeInTheDocument();
    expect(onAnswered).toHaveBeenCalledWith(false);
  });

  it("asks for one hidden value on Show, and lets go of it on Hide", async () => {
    asked(ASKS, (cmd) => (cmd === "sign_in_program_value" ? shown("opened-up") : null));
    await press("Show the value of --client-secret");
    expect(await screen.findByText("opened-up")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        cmd: "sign_in_program_value",
        args: { ...OF, id: "q1", place: "argument", at: 2 },
      },
    ]);
    await press("Hide the value of --client-secret");
    expect(screen.queryByText("opened-up")).toBeNull();
    await press("Show the value of TEAM_TOKEN");
    expect(await screen.findByText("opened-up")).toBeInTheDocument();
    expect(sent[1]?.args).toEqual({ ...OF, id: "q1", place: "variable", at: 1 });
  });

  it("says of a value of more than one word that it is one, and what Show leaves out", async () => {
    asked(
      {
        ...ASKS,
        arguments: [{ text: "--token=", hidden: true, several: true, left_out: false, cut: false }],
        variables: [],
        proxy: {
          text: "http://proxy:3128",
          hidden: false,
          several: false,
          left_out: true,
          cut: false,
        },
      },
      () => shown("sh -c x  y", true),
    );
    expect(
      screen.getByText(
        "value not shown. It holds more than one word: look at it before you continue.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("A user name or password in it is left out.")).toHaveLength(1);
    await press("Show the value of --token");
    expect((await screen.findByText(/sh -c x/)).textContent).toBe("sh -c x  y");
    expect(screen.getAllByText("A user name or password in it is left out.")).toHaveLength(2);
  });

  it("shows the certificate itself, whom it acts as and whether it may ask", () => {
    asked({ ...ASKS, certificate: "b5d4", acts_as: ["as: ada"], interactive_mode: "Always" });
    for (const said of ["/work/team.yaml", "SHA-256 b5d4", "as: ada", "Always"])
      expect(screen.getByText(said)).toBeInTheDocument();
  });

  it("says a cluster is reached without encryption", () => {
    asked({ ...ASKS, unencrypted: true });
    expect(
      screen.getByText(
        "This cluster is reached without encryption, so others on the network can read and change what is sent.",
      ),
    ).toBeInTheDocument();
  });

  it("puts all of a long value in the place of its start", async () => {
    asked(
      {
        ...ASKS,
        arguments: [],
        variables: [{ name: "PATH", value: { ...shown("/start"), cut: true } }],
      },
      () => shown("/start/and/end"),
    );
    expect(screen.getByText("PATH=/start")).toBeInTheDocument();
    expect(screen.getByText("… This is only the start of it.")).toBeInTheDocument();
    await press("Show all of PATH");
    expect(await screen.findByText("PATH=/start/and/end")).toBeInTheDocument();
    expect(screen.queryByText("PATH=/start")).toBeNull();
  });

  it("shows what the program is handed about its cluster, and asks for a hidden detail", async () => {
    asked(
      {
        ...ASKS,
        arguments: [],
        variables: [],
        cluster_details: [
          { name: "audience", value: shown("team") },
          { name: "apiToken", value: { ...shown(""), hidden: true } },
        ],
      },
      () => shown("opened-up"),
    );
    expect(screen.getByText("audience: team")).toBeInTheDocument();
    await press("Show the value of apiToken");
    expect(await screen.findByText("opened-up")).toBeInTheDocument();
    expect(sent.at(-1)?.args).toMatchObject({ place: "detail", at: 1 });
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
