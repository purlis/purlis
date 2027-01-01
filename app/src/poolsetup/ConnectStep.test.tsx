// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupShown, PoolSetupStep } from "../bindings";
import { ConnectStep, overOf, routeOf, tcpRouteOf, verdictsOf } from "./ConnectStep";
import { NOTHING_CHOSEN } from "./PoolStep";
import { selectNamed } from "../ui/select/select.testkit";

const FINGERPRINT = "SHA256:dmeCC9oOb+c7VYVBSUAdgQchZHZQyXKWgKnGQxfh2rA";
const CA =
  "7A:3F:91:0C:5E:D2:84:B6:19:EE:47:2A:C0:6D:F3:58:91:0B:7C:AA:E4:32:6F:1D:88:C5:09:B7:2E:64:D1:3F";

/** A tcp:// machine, reached over Docker's API over TLS (#6267). */
const tlsMachine = (more: Partial<NonNullable<PoolSetupStep["machine"]>> = {}) => ({
  route: "tcp://lab:2376",
  identity: null,
  host: "lab",
  key: null,
  known: null,
  trusted: null,
  now: null,
  engine: null,
  over: "tls",
  tls: null,
  ca: null,
  trusted_ca: null,
  ca_now: null,
  context: null,
  ...more,
});

const step = (more: Partial<PoolSetupStep>): PoolSetupStep => ({
  id: "connect",
  name: "Connect",
  state: "current",
  line: null,
  took_ms: null,
  findings: [],
  next: {
    id: "connect-machine",
    label: "Connect to build-box",
    does: "Reads the key the machine shows, and keeps nothing.",
    command: null,
    url: null,
  },
  skippable: false,
  see: null,
  checks: [],
  other: null,
  machine: {
    route: "ssh://sam@build-box",
    identity: null,
    host: "build-box",
    key: null,
    known: null,
    trusted: null,
    now: null,
    engine: null,
    over: "ssh",
    tls: null,
    ca: null,
    trusted_ca: null,
    ca_now: null,
    context: null,
  },
  cause: null,
  also: null,
  parts: [],
  undo: null,
  admin: null,
  prefill: null,
  forge: null,
  ...more,
});

const shown = (one: PoolSetupStep): PoolSetupShown => ({
  kind: "remote-docker",
  pool: null,
  name: null,
  at: "connect",
  noticed: false,
  others: [],
  recommended: "build-box",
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
  steps: [one],
});

function core(more: Record<string, (args: unknown) => unknown> = {}) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd in more) return more[cmd]?.(args);
    if (cmd === "pool_setup_ssh_hosts") return [];
    if (cmd === "pool_setup_podman_connections") return [];
    if (cmd === "pool_setup_docker_contexts") return [];
    return null;
  });
  return calls;
}

const draw = (one: PoolSetupStep) => {
  const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
  render(<ConnectStep step={one} shown={shown(one)} plane="p" {...props} />);
  return props;
};

afterEach(() => {
  cleanup();
  clearMocks();
});

/** The press at work is the button called `name`, with its mark, and it takes no second press. */
const atWork = (name: string) =>
  waitFor(() => {
    const button = screen.getByRole("button", { name: new RegExp(`^${name}`) });
    expect(button.querySelector(".spinning")).not.toBeNull();
    expect(button).toHaveAttribute("aria-disabled", "true");
  });

describe("ConnectStep", () => {
  it("never says Connected, or ready to run chats, beside a pool whose add was not taken", () => {
    core();
    const one = step({ state: "done", next: null });
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep
        step={one}
        shown={
          {
            ...shown(one),
            pool_state: { pool: "lab", state: "refused", reason: "no room" },
          } as PoolSetupShown
        }
        plane="p"
        {...props}
      />,
    );
    expect(screen.queryByText("Connected")).toBeNull();
    expect(screen.queryByText(/is ready to run your chats/)).toBeNull();
  });

  it("contacts the machine only when Connect to it is pressed, and shows what the core read", async () => {
    const met = shown(step({ next: null }));
    const calls = core({ pool_setup_connect: () => met });
    const props = draw(step({}));
    await screen.findByRole("textbox", { name: "Its address" });
    expect(calls.some((call) => call.cmd === "pool_setup_connect")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Connect to build-box" }));
    await waitFor(() => expect(props.onShown).toHaveBeenCalledWith(met));
  });

  it("picks the machine kept once the SSH settings that name it are read", async () => {
    core({ pool_setup_ssh_hosts: () => ["gpu", "build-box"] });
    draw(
      step({
        machine: {
          route: "ssh://build-box",
          identity: null,
          host: "build-box",
          key: null,
          known: null,
          trusted: null,
          now: null,
          engine: null,
          over: "ssh",
          tls: null,
          ca: null,
          trusted_ca: null,
          ca_now: null,
          context: null,
        },
      }),
    );
    await waitFor(() => expect(screen.getByRole("radio", { name: /build-box/ })).toBeChecked());
  });

  it("keeps a machine typed as Docker's ssh:// route, and contacts nothing", async () => {
    const calls = core();
    const props = draw(step({ machine: null }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Its address" }), "me@gpu");
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_machine",
        args: { route: "ssh://me@gpu", identity: null },
      }),
    );
    expect(props.changed).toHaveBeenCalled();
    expect(calls.some((call) => call.cmd === "pool_setup_connect")).toBe(false);
  });

  it("keeps a Podman connection picked as its route and its key file, and contacts nothing", async () => {
    const calls = core({
      pool_setup_ssh_hosts: () => ["gpu"],
      pool_setup_podman_connections: () => [
        {
          name: "build-box",
          route: "ssh://me@build-box:22/run/user/1000/podman/podman.sock",
          identity: "/home/me/.ssh/id_ed25519",
        },
      ],
    });
    draw(step({ machine: null }));
    await userEvent.click(await screen.findByRole("radio", { name: /build-box/ }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_machine",
        args: {
          route: "ssh://me@build-box:22/run/user/1000/podman/podman.sock",
          identity: "/home/me/.ssh/id_ed25519",
        },
      }),
    );
    expect(screen.getByText("From your Podman connections")).toBeVisible();
    expect(calls.some((call) => call.cmd === "pool_setup_connect")).toBe(false);
  });

  it("keeps a Podman connection's key file even where its route was kept without one", async () => {
    const route = "ssh://me@build-box/run/podman/podman.sock";
    const calls = core({
      pool_setup_podman_connections: () => [
        { name: "build-box", route, identity: "/home/me/.ssh/id_ed25519" },
      ],
    });
    draw(
      step({
        machine: {
          route,
          identity: null,
          host: "build-box",
          key: null,
          known: null,
          trusted: null,
          now: null,
          engine: null,
          over: "ssh",
          tls: null,
          ca: null,
          trusted_ca: null,
          ca_now: null,
          context: null,
        },
      }),
    );
    await userEvent.click(await screen.findByRole("radio", { name: /build-box/ }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_machine",
        args: { route, identity: "/home/me/.ssh/id_ed25519" },
      }),
    );
  });

  it("picks the Podman connection kept once Podman lists it", async () => {
    core({
      pool_setup_podman_connections: () => [
        { name: "other", route: "ssh://me@other/run/podman/podman.sock", identity: null },
        { name: "build-box", route: "ssh://me@build-box/run/podman/podman.sock", identity: null },
      ],
    });
    draw(
      step({
        machine: {
          route: "ssh://me@build-box/run/podman/podman.sock",
          identity: null,
          host: "build-box",
          key: null,
          known: null,
          trusted: null,
          now: null,
          engine: null,
          over: "ssh",
          tls: null,
          ca: null,
          trusted_ca: null,
          ca_now: null,
          context: null,
        },
      }),
    );
    await waitFor(() => expect(screen.getByRole("radio", { name: /build-box/ })).toBeChecked());
  });

  it("trusts exactly the fingerprint it showed", async () => {
    const calls = core({ pool_setup_trust: () => shown(step({ state: "done" })) });
    draw(
      step({
        next: {
          id: "trust-machine",
          label: "Trust this machine",
          does: "Keeps this key for the pool.",
          command: null,
          url: null,
        },
        machine: {
          route: "ssh://sam@build-box",
          identity: null,
          host: "build-box",
          key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
          known: null,
          trusted: null,
          now: null,
          engine: null,
          over: "ssh",
          tls: null,
          ca: null,
          trusted_ca: null,
          ca_now: null,
          context: null,
        },
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Trust this machine" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_trust",
        args: { plane: "p", fingerprint: FINGERPRINT },
      }),
    );
  });

  it("merges Connect and Pool: naming the pool joins the trust, and one press runs every check to a linked runner", async () => {
    const IMAGE = "ghcr.io/purlis/runner@sha256:" + "a".repeat(64);
    const made = shown(step({ state: "done" }));
    const calls = core({
      runner_image_of_this_version: () => ({ state: "ours", image: IMAGE }),
      pool_setup_trust_and_create: () => ({ shown: made, breaks: [], refused: null }),
    });
    const trusting = step({
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool.",
        command: null,
        url: null,
      },
      machine: {
        route: "ssh://sam@build-box",
        identity: null,
        host: "build-box",
        key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
        known: null,
        trusted: null,
        now: null,
        engine: null,
        over: "ssh",
        tls: null,
        ca: null,
        trusted_ca: null,
        ca_now: null,
        context: null,
      },
    });
    const typed = vi.fn();
    const adding = {
      making: false,
      set: vi.fn(),
      typed: "lab",
      type: typed,
      chosen: NOTHING_CHOSEN,
      choose: vi.fn(),
    };
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep step={trusting} shown={shown(trusting)} plane="p" adding={adding} {...props} />,
    );
    expect(screen.getByRole("textbox", { name: "Name the pool" })).toHaveValue("lab");
    await userEvent.click(screen.getByRole("radio", { name: /Only me/ }));
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "runner_image_of_this_version")).toBe(true),
    );
    await userEvent.click(screen.getByRole("button", { name: "Trust and create the pool" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_trust_and_create",
        args: {
          plane: "p",
          fingerprint: FINGERPRINT,
          owned: true,
          adding: expect.objectContaining({ name: "lab", image: IMAGE }),
          start: expect.any(String),
        },
      }),
    );
    await waitFor(() => expect(props.onShown).toHaveBeenCalledWith(made));
    expect(props.changed).toHaveBeenCalled();
    // The rest of the window lists the new pool too, with this setup closed or not (#10265).
    expect(calls.some((call) => call.cmd === "docker_pools")).toBe(true);
  });

  /** A machine that showed its key, waiting to be trusted. */
  const showingItsKey = () =>
    step({
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool.",
        command: null,
        url: null,
      },
      machine: {
        ...tlsMachine({ route: "ssh://sam@build-box", host: "build-box", over: "ssh" }),
        key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
      },
    });
  const aNewPool = (typed: string) => ({
    making: false,
    set: vi.fn(),
    typed,
    type: vi.fn(),
    chosen: NOTHING_CHOSEN,
    choose: vi.fn(),
  });

  it("says what Trust and create is doing and for how long, the image's download included", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const calls = core({
        runner_image_of_this_version: () => ({ state: "ours", image: "img@sha256:a" }),
        pool_setup_trust_and_create: () => new Promise(() => undefined),
        start_chat_step: () => ({ name: "image_pull", sent: null, gives_up_secs: null }),
      });
      render(
        <ConnectStep
          step={showingItsKey()}
          shown={shown(showingItsKey())}
          plane="p"
          adding={aNewPool("lab")}
          onShown={vi.fn()}
          changed={vi.fn()}
          onNext={vi.fn()}
        />,
      );
      const create = await screen.findByRole("button", { name: "Trust and create the pool" });
      await waitFor(() => expect(create).toBeEnabled());
      fireEvent.click(create);
      expect(await screen.findByText("0 s")).toBeInTheDocument();
      await vi.advanceTimersByTimeAsync(65_000);
      expect(await screen.findByText(/^6\d s$/)).toBeInTheDocument();
      expect(screen.getByText(/runner image/, { selector: "[role=status]" })).toBeInTheDocument();
      // The steps read are this press's own.
      const pressed = calls.find((call) => call.cmd === "pool_setup_trust_and_create")?.args;
      const { start } = pressed as { start: string };
      expect(start).toMatch(/^[0-9A-Z]{26}$/);
      expect(calls.find((call) => call.cmd === "start_chat_step")?.args).toEqual({ start });
    } finally {
      vi.useRealTimers();
    }
  });

  it("says a pool's name is taken where it is typed, and contacts nothing with it", async () => {
    const calls = core({
      runner_image_of_this_version: () => ({ state: "ours", image: "img@sha256:a" }),
    });
    render(
      <ConnectStep
        step={showingItsKey()}
        shown={{ ...shown(showingItsKey()), others: ["lab"] }}
        plane="p"
        adding={aNewPool("lab")}
        onShown={vi.fn()}
        changed={vi.fn()}
        onNext={vi.fn()}
      />,
    );
    expect(await screen.findByText("You already have a pool called lab.")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.queryByText(/Reading the runner image this build/)).not.toBeInTheDocument(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Trust and create the pool" }));
    expect(calls.some((call) => call.cmd === "pool_setup_trust_and_create")).toBe(false);
  });

  it("says a sign-in may wait on the person's agent while Docker there is checked", async () => {
    core({ pool_setup_trust: () => new Promise(() => undefined) });
    draw(
      step({
        next: {
          id: "trust-machine",
          label: "Trust this machine",
          does: "Keeps this key for the pool.",
          command: null,
          url: null,
        },
        machine: {
          ...tlsMachine(),
          route: "ssh://sam@build-box",
          host: "build-box",
          over: "ssh",
          key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
        },
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Trust this machine" }));
    expect(await screen.findByText(/approve a sign-in, approve it there/)).toBeInTheDocument();
  });

  it("says why a refused add was refused, and keeps going from the pool the core kept", async () => {
    const IMAGE = "ghcr.io/purlis/runner@sha256:" + "b".repeat(64);
    const kept = shown(step({ state: "attention" }));
    core({
      runner_image_of_this_version: () => ({ state: "ours", image: IMAGE }),
      pool_setup_trust_and_create: () => ({
        shown: kept,
        breaks: [],
        refused: "Docker on build-box refused to start the runner.",
      }),
    });
    const trusting = step({
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool.",
        command: null,
        url: null,
      },
      machine: {
        route: "ssh://sam@build-box",
        identity: null,
        host: "build-box",
        key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
        known: null,
        trusted: null,
        now: null,
        engine: null,
        over: "ssh",
        tls: null,
        ca: null,
        trusted_ca: null,
        ca_now: null,
        context: null,
      },
    });
    const adding = {
      making: false,
      set: vi.fn(),
      typed: undefined,
      type: vi.fn(),
      chosen: NOTHING_CHOSEN,
      choose: vi.fn(),
    };
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep step={trusting} shown={shown(trusting)} plane="p" adding={adding} {...props} />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Trust and create the pool" }));
    expect(await screen.findByText(/refused to start the runner/)).toBeInTheDocument();
    expect(props.onShown).toHaveBeenCalledWith(kept);
    expect(props.changed).not.toHaveBeenCalled();
  });

  it("goes on with the key just confirmed when Check again follows a failed create", async () => {
    const IMAGE = "ghcr.io/purlis/runner@sha256:" + "d".repeat(64);
    const machine = {
      ...tlsMachine(),
      route: "ssh://sam@build-box",
      host: "build-box",
      over: "ssh",
      key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
    };
    const action = (id: string, label: string) =>
      ({ id, label, does: "", command: null, url: null }) as PoolSetupStep["next"];
    const trusting = step({ next: action("trust-machine", "Trust this machine"), machine });
    const found = (cause: string) =>
      step({
        state: "attention",
        cause,
        findings: ["What stopped it."],
        next: action("check-again", "Check again"),
        machine: { ...machine, key: null },
      });
    const calls = core({
      runner_image_of_this_version: () => ({ state: "ours", image: IMAGE }),
      pool_setup_trust_and_create: () => ({
        shown: shown(found("disk-full")),
        breaks: [],
        refused: null,
      }),
      pool_setup_connect: () => shown(trusting),
    });
    const adding = {
      making: false,
      set: vi.fn(),
      typed: undefined,
      type: vi.fn(),
      chosen: NOTHING_CHOSEN,
      choose: vi.fn(),
    };
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    const drawn = (one: PoolSetupStep) => (
      <ConnectStep step={one} shown={shown(one)} plane="p" adding={adding} {...props} />
    );
    const sent = (cmd: string) => calls.filter((call) => call.cmd === cmd).length;
    const { rerender } = render(drawn(trusting));
    await userEvent.click(screen.getByRole("button", { name: "Trust and create the pool" }));
    await waitFor(() => expect(props.onShown).toHaveBeenCalledTimes(1));
    rerender(drawn(found("disk-full")));
    await userEvent.click(await screen.findByRole("button", { name: "Check again" }));
    await waitFor(() => expect(sent("pool_setup_trust_and_create")).toBe(2));
    expect(sent("pool_setup_connect")).toBe(0);
    await waitFor(() => expect(props.onShown).toHaveBeenCalledTimes(2));
    // A sign-in nobody approved in time says nothing of the key: it is held to again too.
    rerender(drawn(found("sign-in-late")));
    expect(screen.getByText("The sign-in didn't finish in time")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Check again" }));
    await waitFor(() => expect(sent("pool_setup_trust_and_create")).toBe(3));
    expect(sent("pool_setup_connect")).toBe(0);
    await waitFor(() => expect(props.onShown).toHaveBeenCalledTimes(3));
    // The core's refusal of a key that is another by now: the key is read again.
    rerender(drawn(found("here")));
    await userEvent.click(await screen.findByRole("button", { name: "Check again" }));
    await waitFor(() => expect(sent("pool_setup_connect")).toBe(1));
    expect(sent("pool_setup_trust_and_create")).toBe(3);
  });

  it("waits for the runner image before Trust and create the pool, and never says the build names none while it is still being read (#7871)", async () => {
    const IMAGE = "ghcr.io/purlis/runner@sha256:" + "c".repeat(64);
    let offer: (image: unknown) => void = () => {};
    const calls = core({
      runner_image_of_this_version: () =>
        new Promise((resolve) => {
          offer = resolve;
        }),
      pool_setup_trust: () => shown(step({ state: "done" })),
      pool_setup_trust_and_create: () => ({
        shown: shown(step({ state: "done" })),
        breaks: [],
        refused: null,
      }),
    });
    const trusting = step({
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool.",
        command: null,
        url: null,
      },
      machine: {
        route: "ssh://sam@build-box",
        identity: null,
        host: "build-box",
        key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
        known: null,
        trusted: null,
        now: null,
        engine: null,
        over: "ssh",
        tls: null,
        ca: null,
        trusted_ca: null,
        ca_now: null,
        context: null,
      },
    });
    const adding = {
      making: false,
      set: vi.fn(),
      typed: "lab",
      type: vi.fn(),
      chosen: NOTHING_CHOSEN,
      choose: vi.fn(),
    };
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep step={trusting} shown={shown(trusting)} plane="p" adding={adding} {...props} />,
    );
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "runner_image_of_this_version")).toBe(true),
    );
    const create = screen.getByRole("button", { name: "Trust and create the pool" });
    expect(create).toBeDisabled();
    expect(screen.getByText(/Reading the runner image this build/)).toBeInTheDocument();
    await userEvent.click(create);
    expect(screen.queryByText(/names no runner image/)).not.toBeInTheDocument();
    expect(calls.some((call) => call.cmd === "pool_setup_trust_and_create")).toBe(false);

    // Trust this machine only needs no image, so it works while the image is read.
    await userEvent.click(screen.getByRole("button", { name: "Trust this machine only" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_trust",
        args: { plane: "p", fingerprint: FINGERPRINT },
      }),
    );

    offer({ state: "ours", image: IMAGE });
    await waitFor(() => expect(create).toBeEnabled());
    expect(screen.queryByText(/Reading the runner image this build/)).not.toBeInTheDocument();
    await userEvent.click(create);
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_trust_and_create",
        args: expect.objectContaining({ adding: expect.objectContaining({ image: IMAGE }) }),
      }),
    );
    expect(screen.queryByText(/names no runner image/)).not.toBeInTheDocument();
  });

  it("says the build names no runner image only once purlis has said it names none (#7871)", async () => {
    const calls = core({ runner_image_of_this_version: () => ({ state: "none_named" }) });
    const trusting = step({
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool.",
        command: null,
        url: null,
      },
      machine: {
        route: "ssh://sam@build-box",
        identity: null,
        host: "build-box",
        key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
        known: null,
        trusted: null,
        now: null,
        engine: null,
        over: "ssh",
        tls: null,
        ca: null,
        trusted_ca: null,
        ca_now: null,
        context: null,
      },
    });
    const adding = {
      making: false,
      set: vi.fn(),
      typed: "lab",
      type: vi.fn(),
      chosen: NOTHING_CHOSEN,
      choose: vi.fn(),
    };
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep step={trusting} shown={shown(trusting)} plane="p" adding={adding} {...props} />,
    );
    const create = screen.getByRole("button", { name: "Trust and create the pool" });
    await waitFor(() => expect(create).toBeEnabled());
    await userEvent.click(create);
    expect(await screen.findByText(/names no runner image/)).toBeInTheDocument();
    expect(calls.some((call) => call.cmd === "pool_setup_trust_and_create")).toBe(false);
  });

  it("says why the runner image could not be read, never that the build names none, when reading it failed (#7871)", async () => {
    const calls = core({
      runner_image_of_this_version: () => {
        throw "The release's image list could not be read.";
      },
    });
    const trusting = step({
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool.",
        command: null,
        url: null,
      },
      machine: {
        route: "ssh://sam@build-box",
        identity: null,
        host: "build-box",
        key: { algorithm: "ssh-ed25519", fingerprint: FINGERPRINT },
        known: null,
        trusted: null,
        now: null,
        engine: null,
        over: "ssh",
        tls: null,
        ca: null,
        trusted_ca: null,
        ca_now: null,
        context: null,
      },
    });
    const adding = {
      making: false,
      set: vi.fn(),
      typed: "lab",
      type: vi.fn(),
      chosen: NOTHING_CHOSEN,
      choose: vi.fn(),
    };
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep step={trusting} shown={shown(trusting)} plane="p" adding={adding} {...props} />,
    );
    const create = screen.getByRole("button", { name: "Trust and create the pool" });
    await waitFor(() => expect(create).toBeEnabled());
    await userEvent.click(create);
    expect(await screen.findByText(/image list could not be read/)).toBeInTheDocument();
    expect(screen.queryByText(/names no runner image/)).not.toBeInTheDocument();
    expect(calls.some((call) => call.cmd === "pool_setup_trust_and_create")).toBe(false);
  });

  it("draws each check line's time, and what a slow one waited on", () => {
    core();
    draw(
      step({
        state: "done",
        machine: {
          route: "ssh://sam@build-box",
          identity: null,
          host: "build-box",
          key: null,
          known: null,
          trusted: null,
          now: null,
          engine: null,
          over: "ssh",
          tls: null,
          ca: null,
          trusted_ca: null,
          ca_now: null,
          context: null,
          checked: [
            "unconfined",
            "unsupported-architecture",
            "image-unreachable",
            "kernel-short",
            "disk-full",
          ],
          took: [
            { cause: "unconfined", took_ms: 120, waiting_on: null },
            {
              cause: "image-unreachable",
              took_ms: 41000,
              waiting_on: "Waiting on build-box to download the runner image from its registry.",
            },
          ],
        },
      }),
    );
    expect(screen.getByText("0.1 s")).toBeInTheDocument();
    expect(screen.getByText("41 s")).toBeInTheDocument();
    expect(screen.getByText(/to download the runner image from its registry/)).toBeInTheDocument();
  });

  it("checks a made pool's machine again now when Check again is pressed, and shows what it read", async () => {
    const read = shown(step({ state: "done" }));
    const calls = core({ pool_setup_check_again: () => read });
    const failing = step({
      state: "attention",
      cause: "engine-silent",
      findings: ["Docker didn't answer on build-box."],
      next: null,
    });
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    render(
      <ConnectStep
        step={failing}
        shown={{ ...shown(failing), pool: "build" }}
        plane="p"
        {...props}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(props.onShown).toHaveBeenCalledWith(read));
    expect(calls).toContainEqual({ cmd: "pool_setup_check_again", args: { plane: "p" } });
    expect(props.changed).not.toHaveBeenCalled();
  });

  it("marks the failing check, those before it passed and those after not reached", () => {
    expect(verdictsOf("not-allowed", false)).toEqual([
      "ok",
      "ok",
      "ok",
      "ok",
      "ok",
      "missing",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
    ]);
    expect(verdictsOf("no-such-name", false)[0]).toBe("missing");
  });

  it("marks the machine as answering, and its key as the line that failed, when SSH answered and no key was saved", () => {
    expect(verdictsOf("not-met", false).slice(0, 3)).toEqual(["ok", "ok", "missing"]);
  });

  it("marks the answer as the line that failed when nothing answered as SSH (#6823 review)", () => {
    expect(verdictsOf("not-ssh", false).slice(0, 3)).toEqual(["ok", "missing", "todo"]);
  });

  it("marks no line as failed or passed when a first contact through a jump host saved no key (#6942 review)", () => {
    expect(verdictsOf("not-met-through", false).every((one) => one === "todo")).toBe(true);
  });

  it("marks no line of the engine's as passed that doctor didn't run (#6272 review)", () => {
    const reached = ["ok", "ok", "ok", "ok", "ok", "ok", "ok"];
    expect(verdictsOf(null, true)).toEqual([...reached, "todo", "todo", "todo", "todo", "todo"]);
    const onConnect = {
      checked: ["unconfined", "unsupported-architecture", "kernel-short"],
      diskUnmeasured: false,
    };
    expect(verdictsOf(null, true, "ssh", onConnect)).toEqual([
      ...reached,
      "ok",
      "ok",
      "ok",
      "todo",
      "todo",
    ]);
    const every = {
      checked: [
        "unconfined",
        "unsupported-architecture",
        "kernel-short",
        "image-unreachable",
        "disk-full",
      ],
      diskUnmeasured: false,
    };
    expect(verdictsOf(null, true, "ssh", every).every((one) => one === "ok")).toBe(true);
    const unmeasured = {
      checked: ["unconfined", "unsupported-architecture", "image-unreachable"],
      diskUnmeasured: true,
    };
    expect(verdictsOf(null, true, "tls", unmeasured).at(-1)).toBe("warn");
  });

  it("says every check passed only where every line passed, and a disk it couldn't measure", () => {
    core();
    const done = (checked: string[], disk_unmeasured: boolean) =>
      step({
        state: "done",
        next: null,
        machine: {
          ...tlsMachine({ route: "ssh://sam@build-box", host: "build-box", over: "ssh" }),
          trusted: { algorithm: "ED25519", fingerprint: FINGERPRINT },
          engine: "ABCD",
          checked,
          disk_unmeasured,
        },
      });
    draw(done(["unconfined", "unsupported-architecture"], false));
    expect(screen.queryByText("Every check passed")).toBeNull();
    expect(screen.getByText("Connected")).toBeTruthy();
    cleanup();
    draw(done(["unconfined", "unsupported-architecture", "image-unreachable"], true));
    expect(screen.getByText("purlis couldn't measure its disk")).toBeTruthy();
    cleanup();
    draw(
      done(
        [
          "unconfined",
          "unsupported-architecture",
          "kernel-short",
          "image-unreachable",
          "disk-full",
        ],
        false,
      ),
    );
    expect(screen.getByText("Every check passed")).toBeTruthy();
  });

  it("offers another image, on a new setup of the same machine, for an image of your own", async () => {
    core();
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn(), onConnectAgain: vi.fn() };
    render(
      <ConnectStep
        step={step({
          state: "attention",
          cause: "unsupported-architecture",
          findings: ["build-box is linux/amd64, and your image is built for linux/arm64."],
          next: {
            id: "change-image",
            label: "Use another image",
            does: "Starts setting up a new pool on build-box.",
            command: null,
            url: null,
          },
          prefill: { route: "ssh://sam@build-box", context: null },
        })}
        shown={{ ...shown(step({})), pool: "builds" }}
        plane="p"
        {...props}
      />,
    );
    expect(screen.getByText("Your image isn't built for that machine")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Use another image" }));
    expect(props.onConnectAgain).toHaveBeenCalledWith({
      route: "ssh://sam@build-box",
      context: null,
    });
  });

  it("fails Docker's line for an SSH server that refuses forwarding, after the sign-in passed", () => {
    expect(verdictsOf("forwarding-refused", false)).toEqual([
      "ok",
      "ok",
      "ok",
      "ok",
      "missing",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
    ]);
  });

  it("names the host's kernel after its platform, unchecked where its release wasn't read (#7084)", () => {
    expect(verdictsOf("kernel-short", false).indexOf("missing")).toBe(9);
    expect(verdictsOf("kernel-short", false, "tls").indexOf("missing")).toBe(8);
    const unread = { checked: ["unconfined", "unsupported-architecture"], diskUnmeasured: false };
    expect(verdictsOf(null, true, "ssh", unread)[9]).toBe("todo");
  });

  it("asks the engine last, in the core's order, over SSH and over TLS alike", () => {
    const order = [
      "unconfined",
      "unsupported-architecture",
      "kernel-short",
      "image-unreachable",
      "disk-full",
    ];
    order.forEach((cause, at) => {
      expect(verdictsOf(cause, false).indexOf("missing")).toBe(7 + at);
      expect(verdictsOf(cause, false, "tls").indexOf("missing")).toBe(6 + at);
    });
    expect(verdictsOf("pool-engine-changed", false).indexOf("missing")).toBe(6);
  });

  it("shows a finding's commands under See what this does, beside its one way on", async () => {
    core();
    draw(
      step({
        state: "attention",
        cause: "disk-full",
        findings: ["Docker's disk on build-box is full, so purlis makes no runner there."],
        next: {
          id: "check-again",
          label: "Check again",
          does: "Contacts the machine again and runs its checks. For a pool already made, that downloads the runner image there where it is missing, which can take a few minutes. Nothing else changes.",
          command: null,
          url: null,
        },
        see: {
          note: "The first shows what takes Docker's disk on build-box.",
          text: "docker -H ssh://sam@build-box system df\ndocker -H ssh://sam@build-box system prune",
        },
      }),
    );
    expect(screen.getByText("Docker's disk there is full")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "See what this does" }));
    expect(screen.getByText(/system prune/)).toBeTruthy();
  });

  it("shows the words for the machine's admin to copy, and asks nothing of the core", async () => {
    const calls = core();
    draw(
      step({
        state: "attention",
        cause: "not-allowed",
        findings: ["sam on build-box isn't allowed to use Docker."],
        next: {
          id: "check-again",
          label: "Check again",
          does: "Contacts the machine again and runs its checks. For a pool already made, that downloads the runner image there where it is missing, which can take a few minutes. Nothing else changes.",
          command: null,
          url: null,
        },
        also: {
          id: "send-to-admin",
          label: "Send to your admin",
          does: "Shows the words to send the machine's admin.",
          command: null,
          url: null,
        },
        admin: "Hello. Route: ssh://sam@build-box",
      }),
    );
    expect(screen.queryByText(/Route: ssh:\/\/sam@build-box/)).toBeNull();
    const toggle = screen.getByRole("button", { name: "Send to your admin" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    await userEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(/Route: ssh:\/\/sam@build-box/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Copy/ })).toBeTruthy();
    expect(calls.some((call) => call.cmd === "pool_setup_ask_admin")).toBe(false);
  });

  it("spells a host as Docker's ssh:// route", () => {
    expect(routeOf(" sam@build-box ")).toBe("ssh://sam@build-box");
    expect(routeOf("ssh://build-box")).toBe("ssh://build-box");
    expect(routeOf("")).toBe("");
  });

  it("offers SSH first, and over TLS keeps the machine as a tcp:// route, contacting nothing", async () => {
    const calls = core();
    draw(step({ machine: null }));
    const ssh = await screen.findByRole("radio", { name: /SSH/ });
    expect(ssh).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: /Docker's API over TLS/ }));
    await userEvent.type(
      await screen.findByRole("textbox", { name: "The machine's address" }),
      "lab:2376",
    );
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_machine",
        args: { route: "tcp://lab:2376", identity: null },
      }),
    );
    expect(calls.some((call) => call.cmd === "pool_setup_connect")).toBe(false);
  });

  it("keeps the TLS files once all are named, the key from a vault by its names alone", async () => {
    const calls = core({
      pool_setup_tls_files: () => shown(step({})),
      vault_entries: () => [{ vault: "docker-box", keys: ["TLS_KEY"] }],
    });
    draw(step({ machine: tlsMachine(), cause: "plain-tcp", state: "attention" }));
    // A tcp:// machine without its files is plain TCP, refused, until TLS is chosen.
    await userEvent.click(await screen.findByRole("button", { name: "Use TLS instead" }));
    await userEvent.type(
      await screen.findByRole("textbox", { name: "Authority (CA) file" }),
      "/home/me/ca.pem",
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Certificate" }), "/home/me/cert.pem");
    await userEvent.click(screen.getByRole("radio", { name: /In a vault entry/ }));
    // A pasted key is refused, pointing to the vault, and nothing of it is kept (#3186).
    fireEvent.paste(selectNamed("Vault entry"), {
      clipboardData: { getData: () => "stand-in-literal-3186" },
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /names a vault entry and never holds a secret itself/,
    );
    expect(await screen.findByRole("button", { name: "Open vault…" })).toBeVisible();
    await userEvent.click(selectNamed("Vault entry"));
    await userEvent.click(await screen.findByRole("option", { name: "TLS_KEY" }));
    expect(JSON.stringify(calls)).not.toContain("stand-in-literal-3186");
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_tls_files",
        args: {
          plane: "p",
          ca: "/home/me/ca.pem",
          cert: "/home/me/cert.pem",
          key: null,
          keyVault: "docker-box",
          keyName: "TLS_KEY",
        },
      }),
    );
    // Connect to waits, and isn't named for the machine, until what is typed is what is kept.
    expect(screen.getByRole("button", { name: "Connect" })).toBeDisabled();
  });

  it("connects to a tcp:// machine once its files are kept", async () => {
    const calls = core({ pool_setup_connect: () => shown(step({})) });
    draw(
      step({
        machine: tlsMachine({
          tls: {
            ca: "/ca.pem",
            cert: "/cert.pem",
            key: "/key.pem",
            key_vault: null,
            key_name: null,
          },
        }),
        next: {
          id: "connect-machine",
          label: "Connect to lab",
          does: "Reads the CA file.",
          command: null,
          url: null,
        },
      }),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Connect to lab" }));
    await waitFor(() =>
      expect(calls).toContainEqual({ cmd: "pool_setup_connect", args: { plane: "p" } }),
    );
  });

  it("trusts a tcp:// machine by the fingerprint of the authority it showed", async () => {
    const calls = core();
    draw(
      step({
        next: {
          id: "trust-machine",
          label: "Trust this machine",
          does: "Keeps this CA for the pool.",
          command: null,
          url: null,
        },
        machine: tlsMachine({
          tls: {
            ca: "/ca.pem",
            cert: "/cert.pem",
            key: "/key.pem",
            key_vault: null,
            key_name: null,
          },
          ca: { fingerprint: CA, subject: "CN=lab CA", file: "/ca.pem" },
        }),
      }),
    );
    expect(await screen.findByText("CN=lab CA")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Trust this machine" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_trust",
        args: { plane: "p", fingerprint: CA },
      }),
    );
  });

  it("checks a TLS machine's certificate in place of a sign-in", () => {
    expect(verdictsOf("tls-wrong-name", false, "tls")).toEqual([
      "ok",
      "ok",
      "ok",
      "missing",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
      "todo",
    ]);
    expect(verdictsOf("tls-client-refused", false, "tls")[3]).toBe("missing");
  });

  it("spells a TLS machine as tcp:// and tells the routes apart", () => {
    expect(tcpRouteOf(" lab:2376 ")).toBe("tcp://lab:2376");
    expect(tcpRouteOf("tcp://lab")).toBe("tcp://lab");
    const files = { ca: "/ca", cert: "/c", key: "/k", key_vault: null, key_name: null };
    expect(overOf(tlsMachine({ tls: files }))).toBe("tls");
    expect(overOf(tlsMachine()), "plain TCP, no files").toBe("ssh");
    expect(overOf(tlsMachine({ route: "ssh://lab", tls: null }))).toBe("ssh");
    expect(overOf(null)).toBe("ssh");
  });

  it("keeps the route choice when SSH is chosen back from TLS, before the core reads again", async () => {
    core();
    draw(step({ machine: tlsMachine(), cause: "plain-tcp", state: "attention" }));
    await userEvent.click(await screen.findByRole("button", { name: "Use TLS instead" }));
    await userEvent.click(await screen.findByRole("radio", { name: /SSH/ }));
    expect(screen.getByRole("radio", { name: /Docker's API over TLS/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Use SSH instead" })).toBeNull();
  });

  it("shows a file typed from the home as purlis keeps it, and connects once kept", async () => {
    const files = (ca: string) => ({
      ca,
      cert: "/home/me/cert.pem",
      key: "/home/me/key.pem",
      key_vault: null,
      key_name: null,
    });
    const kept = step({
      machine: tlsMachine({ tls: files("/home/me/ca.pem") }),
      next: {
        id: "connect-machine",
        label: "Connect to lab",
        does: "Reads the CA file.",
        command: null,
        url: null,
      },
    });
    core({ pool_setup_tls_files: () => shown(kept) });
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
    const one = step({ machine: tlsMachine(), cause: "plain-tcp", state: "attention" });
    const { rerender } = render(<ConnectStep step={one} shown={shown(one)} plane="p" {...props} />);
    await userEvent.click(await screen.findByRole("button", { name: "Use TLS instead" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Authority (CA) file" }), "~/ca.pem");
    await userEvent.type(screen.getByRole("textbox", { name: "Certificate" }), "/home/me/cert.pem");
    await userEvent.type(screen.getByRole("textbox", { name: "Key" }), "/home/me/key.pem");
    await waitFor(() => expect(props.onShown).toHaveBeenCalled());
    rerender(<ConnectStep step={kept} shown={shown(kept)} plane="p" {...props} />);
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Authority (CA) file" })).toHaveValue(
        "/home/me/ca.pem",
      ),
    );
    expect(screen.getByRole("button", { name: "Connect to lab" })).toBeEnabled();
  });

  it("says why its files could not be kept (#10789)", async () => {
    core({
      pool_setup_tls_files: () => {
        throw new Error("the core went away");
      },
    });
    draw(step({ machine: tlsMachine(), cause: "plain-tcp", state: "attention" }));
    await userEvent.click(await screen.findByRole("button", { name: "Use TLS instead" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Authority (CA) file" }), "/a/ca.pem");
    await userEvent.type(screen.getByRole("textbox", { name: "Certificate" }), "/a/cert.pem");
    await userEvent.type(screen.getByRole("textbox", { name: "Key" }), "/a/key.pem");
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
  });

  // From a Docker context (#6268).

  const sshContext = {
    name: "build-box",
    current: true,
    over: "ssh",
    route: "ssh://me@build-box",
    refused: null,
  };

  it("keeps a Docker context picked by its name, for the core to read again, and contacts nothing", async () => {
    const calls = core({
      pool_setup_ssh_hosts: () => ["gpu"],
      pool_setup_docker_contexts: () => [sshContext],
    });
    const props = draw(step({ machine: null }));
    await userEvent.click(await screen.findByRole("radio", { name: /build-box/ }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_docker_context",
        args: { name: "build-box" },
      }),
    );
    expect(props.changed).toHaveBeenCalled();
    expect(screen.getByText("From your Docker contexts")).toBeVisible();
    expect(calls.some((call) => call.cmd === "pool_setup_machine")).toBe(false);
    expect(calls.some((call) => call.cmd === "pool_setup_connect")).toBe(false);
  });

  it("says why a picked context could not be kept (#10789)", async () => {
    core({
      pool_setup_ssh_hosts: () => ["gpu"],
      pool_setup_docker_contexts: () => [sshContext],
      pool_setup_docker_context: () => {
        throw new Error("the core went away");
      },
    });
    const props = draw(step({ machine: null }));
    await userEvent.click(await screen.findByRole("radio", { name: /build-box/ }));
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
    expect(props.changed).not.toHaveBeenCalled();
  });

  it("picks the Docker context kept, and never takes its route for a machine typed", async () => {
    const calls = core({ pool_setup_docker_contexts: () => [sshContext] });
    draw(
      step({
        machine: {
          ...tlsMachine(),
          route: "ssh://me@build-box",
          host: "build-box",
          over: "ssh",
          context: "build-box",
        },
      }),
    );
    await waitFor(() => expect(screen.getByRole("radio", { name: /build-box/ })).toBeChecked());
    await new Promise((resolve) => setTimeout(resolve, 600));
    expect(calls.some((call) => call.cmd === "pool_setup_machine")).toBe(false);
    expect(calls.some((call) => call.cmd === "pool_setup_docker_context")).toBe(false);
  });

  it("leaves out a context on this machine's own socket, which is no other machine", async () => {
    core({
      pool_setup_ssh_hosts: () => ["gpu"],
      pool_setup_docker_contexts: () => [
        sshContext,
        { name: "desktop-linux", current: false, over: "here", route: null, refused: null },
      ],
    });
    draw(step({ machine: null }));
    expect(await screen.findByRole("radio", { name: /build-box/ })).toBeVisible();
    expect(screen.queryByRole("radio", { name: /desktop-linux/ })).toBeNull();
  });

  it("picks and keeps no machine until the person picks one", async () => {
    const calls = core({ pool_setup_ssh_hosts: () => ["github.com", "gpu"] });
    draw(step({ machine: null }));
    const first = await screen.findByRole("radio", { name: /github\.com/ });
    // Longer than a pick waits before it is kept.
    await new Promise((done) => setTimeout(done, 600));
    expect(first).not.toBeChecked();
    expect(screen.getByRole("radio", { name: /Another machine/ })).not.toBeChecked();
    expect(calls.some((call) => call.cmd === "pool_setup_machine")).toBe(false);
    await userEvent.click(screen.getByRole("radio", { name: /gpu/ }));
    await waitFor(() => expect(calls.some((call) => call.cmd === "pool_setup_machine")).toBe(true));
  });

  it("offers a TLS context on Docker's API over TLS, its files the context's own", async () => {
    const calls = core({
      pool_setup_docker_contexts: () => [
        sshContext,
        { name: "lab", current: false, over: "tls", route: "tcp://lab:2376", refused: null },
      ],
    });
    draw(step({ machine: null }));
    await userEvent.click(await screen.findByRole("radio", { name: /Docker's API over TLS/ }));
    await userEvent.click(await screen.findByRole("radio", { name: /^lab/ }));
    await waitFor(() =>
      expect(calls).toContainEqual({ cmd: "pool_setup_docker_context", args: { name: "lab" } }),
    );
    expect(calls.some((call) => call.cmd === "pool_setup_tls_files")).toBe(false);
  });

  it("says a pool's context moved, and keeps the pool as it is or connects again", async () => {
    const calls = core();
    const moved = step({
      state: "attention",
      cause: "context-moved",
      findings: [
        "Your context build-box now points somewhere else than this pool. Connect again to follow it, or keep the pool as it is.",
      ],
      next: {
        id: "connect-again",
        label: "Connect again",
        does: "Starts setting up a pool on the machine build-box names now.",
        command: null,
        url: null,
      },
      other: {
        id: "keep-pool-as-it-is",
        label: "Keep the pool as it is",
        does: "The pool stays on the machine it runs on now.",
        command: null,
        url: null,
      },
      prefill: { route: "ssh://me@new-box", context: "build-box" },
      machine: {
        ...tlsMachine(),
        route: "ssh://me@build-box/var/run/docker.sock",
        host: "build-box",
        over: "ssh",
        context: "build-box",
      },
    });
    const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn(), onConnectAgain: vi.fn() };
    render(
      <ConnectStep step={moved} shown={{ ...shown(moved), pool: "build" }} plane="p" {...props} />,
    );
    expect(await screen.findByText("Your context points somewhere else")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Connect again" }));
    expect(props.onConnectAgain).toHaveBeenCalledWith({
      route: "ssh://me@new-box",
      context: "build-box",
    });
    await userEvent.click(screen.getByRole("button", { name: "Keep the pool as it is" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_setup_keep_pool_as_it_is",
        args: { pool: "build" },
      }),
    );
    expect(props.changed).toHaveBeenCalled();
  });

  describe("a made pool whose pin no longer holds (#6270)", () => {
    const OTHER = "SHA256:tGq2HWbnxdQ1Q3yxD6vk2u0bxs6WtJ5gT3f7a6Fe8E0";
    const changed = step({
      state: "attention",
      cause: "pool-pin-changed",
      findings: ["build-box shows a different key than the one you trusted."],
      next: {
        id: "check-and-trust-again",
        label: "Check and trust again",
        does: "Shows the key the machine shows now, for you to check and trust.",
        command: null,
        url: null,
      },
    });
    const metAgain = step({
      findings: ["This is the key build-box shows now."],
      next: {
        id: "trust-machine",
        label: "Trust this machine",
        does: "Keeps this key for the pool in place of the one trusted.",
        command: null,
        url: null,
      },
      machine: tlsMachine({
        route: "ssh://sam@build-box",
        host: "build-box",
        over: "ssh",
        key: { algorithm: "ED25519", fingerprint: OTHER },
        trusted: { algorithm: "ED25519", fingerprint: FINGERPRINT },
      }),
    });
    const made = (one: PoolSetupStep): PoolSetupShown => ({ ...shown(one), pool: "builds" });

    it("meets the machine again on Check and trust again, for the pool it is", async () => {
      const calls = core({ pool_setup_check_and_trust_again: () => made(metAgain) });
      const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
      render(<ConnectStep step={changed} shown={made(changed)} plane="p" {...props} />);
      await userEvent.click(await screen.findByRole("button", { name: "Check and trust again" }));
      await waitFor(() => expect(props.onShown).toHaveBeenCalledWith(made(metAgain)));
      expect(calls.find((call) => call.cmd === "pool_setup_check_and_trust_again")?.args).toEqual({
        plane: "p",
        pool: "builds",
      });
      expect(calls.some((call) => call.cmd === "pool_setup_trust_again")).toBe(false);
    });

    it("shows the key it shows now beside the one trusted, and trusts that one for the pool", async () => {
      const calls = core({
        pool_setup_trust_again: () => made(step({ state: "done", next: null })),
      });
      const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
      render(<ConnectStep step={metAgain} shown={made(metAgain)} plane="p" {...props} />);
      expect(await screen.findByText(OTHER)).toBeInTheDocument();
      // The key trusted before stays on the machine's card, marked Trusted.
      expect(screen.getByText(FINGERPRINT)).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Trust this machine" }));
      await waitFor(() => expect(props.onShown).toHaveBeenCalled());
      expect(calls.find((call) => call.cmd === "pool_setup_trust_again")?.args).toEqual({
        plane: "p",
        pool: "builds",
        fingerprint: OTHER,
      });
      expect(calls.some((call) => call.cmd === "pool_setup_trust")).toBe(false);
    });

    it("never forgets a made pool's machine on This isn't it", async () => {
      const calls = core({ pool_setup_check_again: () => made(changed) });
      const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
      render(<ConnectStep step={metAgain} shown={made(metAgain)} plane="p" {...props} />);
      await userEvent.click(await screen.findByRole("button", { name: "This isn't it" }));
      await waitFor(() => expect(props.onShown).toHaveBeenCalledWith(made(changed)));
      expect(calls.some((call) => call.cmd === "pool_setup_machine")).toBe(false);
    });
  });

  describe("who can sign in to the machine (#6271)", () => {
    const PIN = '{"engine":"ABCD","hostKey":"ssh-ed25519 AAAA"}';
    const trusted = (owned: boolean) =>
      step({
        state: "done",
        next: null,
        machine: tlsMachine({
          route: "ssh://sam@build-box/var/run/docker.sock",
          host: "build-box",
          over: "ssh",
          trusted: { algorithm: "ED25519", fingerprint: FINGERPRINT },
          owned,
          pin: PIN,
        }),
      });
    const MINE = "Only me, and people I trust with my logins";
    const saving = () => screen.getByRole("button", { name: "Save who can sign in to build-box" });

    it("asks once every check passed, with not sure recommended and chosen", async () => {
      core();
      draw(trusted(false));
      const asked = await screen.findByRole("radiogroup", {
        name: "Who can sign in to build-box?",
      });
      expect(asked).toBeInTheDocument();
      expect(screen.getByRole("radio", { name: /Others might, or I.m not sure/ })).toBeChecked();
      expect(screen.getByRole("radio", { name: MINE })).not.toBeChecked();
      expect(screen.queryByText(/owned/i)).toBeNull();
      expect(
        screen.getByText(/in Settings › Pools, under the pool's Settings/),
      ).toBeInTheDocument();
    });

    it("keeps the answer for the machine trusted, before the pool is made, once Save is pressed", async () => {
      const calls = core();
      const props = draw(trusted(false));
      await userEvent.click(await screen.findByRole("radio", { name: MINE }));
      expect(calls.some((call) => call.cmd === "pool_setup_choose_owned")).toBe(false);
      await userEvent.click(saving());
      await waitFor(() => expect(props.changed).toHaveBeenCalled());
      expect(calls.find((call) => call.cmd === "pool_setup_choose_owned")?.args).toEqual({
        owned: true,
        pin: PIN,
      });
      expect(calls.some((call) => call.cmd === "set_remote_pool_owned")).toBe(false);
    });

    it("says why the answer could not be kept, and can be saved again (#10789)", async () => {
      core({
        pool_setup_choose_owned: () => {
          throw new Error("the core went away");
        },
      });
      const props = draw(trusted(false));
      await userEvent.click(await screen.findByRole("radio", { name: /Only me/ }));
      await userEvent.click(saving());
      expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
      expect(props.changed).not.toHaveBeenCalled();
      await waitFor(() => expect(saving()).not.toHaveAttribute("aria-disabled"));
    });

    it("asks before taking back a made pool's mark, which forgets its logins", async () => {
      const calls = core();
      const props = { onShown: vi.fn(), changed: vi.fn(), onNext: vi.fn() };
      const one = trusted(true);
      render(
        <ConnectStep step={one} shown={{ ...shown(one), pool: "builds" }} plane="p" {...props} />,
      );
      await userEvent.click(
        await screen.findByRole("radio", { name: /Others might, or I.m not sure/ }),
      );
      await userEvent.click(saving());
      await screen.findByText(/forgets the logins you allowed on pool builds/);
      expect(calls.some((call) => call.cmd === "set_remote_pool_owned")).toBe(false);
      await userEvent.click(screen.getByRole("button", { name: "Forget its logins" }));
      await waitFor(() => expect(props.changed).toHaveBeenCalled());
      expect(calls.find((call) => call.cmd === "set_remote_pool_owned")?.args).toEqual({
        name: "builds",
        owned: false,
        pin: PIN,
      });
      expect(calls.some((call) => call.cmd === "pool_setup_choose_owned")).toBe(false);
    });

    it("sends nothing while the keyboard moves through the answers", async () => {
      const calls = core();
      const props = draw(trusted(false));
      const notSure = await screen.findByRole("radio", { name: /Others might, or I.m not sure/ });
      notSure.focus();
      await userEvent.keyboard("{ArrowDown}");
      const mine = screen.getByRole("radio", { name: MINE });
      await waitFor(() => expect(mine).toHaveFocus());
      expect(mine).toBeChecked();
      await userEvent.keyboard("{ArrowUp}");
      await userEvent.keyboard("{ArrowDown}");
      expect(mine).toBeEnabled();
      expect(
        calls.filter(
          (call) => call.cmd === "pool_setup_choose_owned" || call.cmd === "set_remote_pool_owned",
        ),
      ).toEqual([]);
      expect(props.changed).not.toHaveBeenCalled();
    });

    it("says a machine over TLS is pinned by its CA, not a key", async () => {
      core();
      draw(
        step({
          state: "done",
          next: null,
          machine: tlsMachine({ trusted_ca: "SHA256:ca", engine: "ABCD", owned: false, pin: "{}" }),
        }),
      );
      await screen.findByRole("radiogroup", { name: "Who can sign in to lab?" });
      expect(screen.getByText(/If lab's CA ever changes/)).toBeInTheDocument();
      expect(screen.queryByText(/key ever changes/)).toBeNull();
    });

    it("is not asked before the machine is trusted", async () => {
      core();
      draw(step({}));
      await screen.findByRole("textbox", { name: "Its address" });
      expect(screen.queryByRole("radiogroup", { name: /Who can sign in/ })).toBeNull();
    });
  });
});

describe("a press beside a finding (#10789)", () => {
  const next = (id: string, label: string) => ({ id, label, does: "", command: null, url: null });
  const pinChanged = step({
    state: "attention",
    cause: "pool-pin-changed",
    findings: ["build-box shows a different key than the one you trusted."],
    next: next("check-and-trust-again", "Check and trust again"),
  });
  const made = (one: PoolSetupStep): PoolSetupShown => ({ ...shown(one), pool: "builds" });
  const draw = (one: PoolSetupStep) =>
    render(
      <ConnectStep
        step={one}
        shown={made(one)}
        plane="p"
        onShown={() => {}}
        changed={() => {}}
        onNext={() => {}}
      />,
    );
  const sent = (calls: { cmd: string }[], cmd: string) =>
    calls.filter((one) => one.cmd === cmd).length;

  it.each([
    ["Check and trust again", "pool_setup_check_and_trust_again", "Check again"],
    ["Check again", "pool_setup_check_again", "Check and trust again"],
  ])(
    "shows %s at work, takes no second press and holds the one beside it",
    async (name, cmd, other) => {
      const calls = core({ [cmd]: () => new Promise(() => {}) });
      draw(pinChanged);
      await userEvent.click(await screen.findByRole("button", { name }));
      await atWork(name);
      const beside = screen.getByRole("button", { name: other });
      expect(beside).toHaveAttribute("aria-disabled", "true");
      expect(beside.querySelector(".spinning")).toBeNull();
      await userEvent.click(screen.getByRole("button", { name: new RegExp(`^${name}`) }));
      await userEvent.click(beside);
      expect(
        sent(calls, "pool_setup_check_and_trust_again") + sent(calls, "pool_setup_check_again"),
      ).toBe(1);
    },
  );

  it("shows Keep the pool as it is at work, and sends it once", async () => {
    const calls = core({ pool_setup_keep_pool_as_it_is: () => new Promise(() => {}) });
    draw(
      step({
        state: "attention",
        cause: "context-moved",
        findings: ["The context moved."],
        next: next("connect-again", "Connect again"),
        other: next("keep-as-it-is", "Keep the pool as it is"),
      }),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Keep the pool as it is" }));
    await atWork("Keep the pool as it is");
    const again = screen.getByRole("button", { name: "Connect again" });
    expect(again).toHaveAttribute("aria-disabled", "true");
    expect(again.querySelector(".spinning")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /^Keep the pool as it is/ }));
    expect(sent(calls, "pool_setup_keep_pool_as_it_is")).toBe(1);
  });

  it("says why a pick was rejected", async () => {
    core({
      pool_setup_machine: () => {
        throw new Error("the core went away");
      },
    });
    draw(step({ machine: null }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Its address" }), "me@gpu");
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
  });

  it("says why a call was rejected, and can be pressed again", async () => {
    core({
      pool_setup_check_again: () => {
        throw new Error("the core went away");
      },
    });
    draw(pinChanged);
    await userEvent.click(await screen.findByRole("button", { name: "Check again" }));
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Check again" })).not.toHaveAttribute(
      "aria-disabled",
    );
    expect(screen.queryByText(/^Checking build-box again/)).toBeNull();
  });
});
