// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "../App";
import type { PhonePairingShown, PhoneRouteShown, PhonesShown } from "../bindings";
import { forgetThisLaunch } from "../regions";
import { GLOBAL } from "../windowprefs";
import { agoSaid, routeSaid } from "./phones";

/**
 * **Settings › You › This machine › Phones** (#9759, #9760), in the whole window: nothing is
 * turned on but by the person, a phone is removed only once asked, and one is paired only by the
 * six digits typed here.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const HOME_NETWORK = {
  id: "en0 192.168.8.0/24 04:d9",
  kind: "local" as const,
  name: "en0",
  range: "192.168.8.0/24",
};
const VPN = {
  id: "utun4 100.64.0.0/10",
  kind: "private" as const,
  name: "utun4",
  range: "100.64.0.0/10",
};

const OFF: PhoneRouteShown = {
  on: false,
  port: 47_810,
  network: null,
  networks: [HOME_NETWORK],
  listening: [],
  trouble: null,
};
const ON: PhoneRouteShown = { ...OFF, on: true, network: HOME_NETWORK };

const LIVE: PhonePairingShown = {
  seconds_left: 120,
  used: false,
  waiting: null,
  tried: 0,
  ended: null,
};

let now: PhonesShown;
let sent: { cmd: string; args: Record<string, unknown> }[];
/** What `confirm_phone` refuses with, if it does. */
let wrong: string | undefined;

beforeEach(() => {
  forgetThisLaunch();
  (globalThis as Record<string, unknown>)[GLOBAL] = {
    layout: { path: "/home/op/.config/charter/layout.json", found: false, document: null },
    theme: { path: "", found: false, document: null, trouble: null },
  };
  now = { phones: [], route: OFF, pairing: null };
  sent = [];
  wrong = undefined;
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      if (cmd === "plane_at_launch") return { plane: null, from: null, why: "no plane here" };
      if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
      if (cmd === "planes_to_restore") return { windows: [], dropped: [], gone: [] };
      if (cmd === "this_machine") return { projects: [], dropped: [], forgetful: null };
      if (cmd === "update_channel") return "stable";
      if (cmd === "phones_shown") return structuredClone(now);
      if (cmd === "set_phone_route" && now.route !== null) {
        sent.push({ cmd, args: a });
        const network = now.route.networks.find((one) => one.id === a.network);
        now = {
          ...now,
          route: {
            ...now.route,
            on: a.on as boolean,
            network: network ?? now.route.network,
            port: (a.port as number | null) ?? now.route.port,
          },
        };
        return null;
      }
      if (cmd === "remove_phone") {
        sent.push({ cmd, args: a });
        now = { ...now, phones: now.phones.filter((one) => one.device !== a.device) };
        return null;
      }
      if (cmd === "pair_phone") {
        sent.push({ cmd, args: {} });
        now = { ...now, pairing: LIVE };
        return "PURLIS-PAIR-1:code;home;key;192.168.8.23;47810";
      }
      if (cmd === "confirm_phone") {
        sent.push({ cmd, args: a });
        if (wrong !== undefined) throw wrong;
        return null;
      }
      if (cmd === "cancel_phone_pairing") {
        sent.push({ cmd, args: {} });
        return null;
      }
      return null;
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  cleanup();
  clearMocks();
  Reflect.deleteProperty(globalThis, GLOBAL);
});

async function phonesPage() {
  render(<App />);
  await userEvent.keyboard("{F2}");
  await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard("Settings…");
  await userEvent.keyboard("{Enter}");
  const nav = await screen.findByRole("navigation", { name: "Groups" });
  await userEvent.click(within(nav).getByRole("button", { name: "Phones" }));
  return screen.findByRole("region", { name: "Phones" });
}

const commandsSent = () => sent.map((one) => one.cmd);

describe("You › This machine › Phones", () => {
  it("shows the route off, and asks for nothing until the person turns it on", async () => {
    const page = await phonesPage();

    expect(await within(page).findByText("Off. This machine listens for no phone.")).toBeVisible();
    expect(within(page).getByRole("switch", { name: "Let phones connect" })).not.toBeChecked();
    expect(within(page).getByRole("button", { name: "Pair a phone…" })).toBeDisabled();
    expect(sent).toEqual([]);
  });

  it("turns the route on, on the one network this machine is on", async () => {
    const page = await phonesPage();
    await within(page).findByText("Off. This machine listens for no phone.");

    await userEvent.click(within(page).getByRole("switch", { name: "Let phones connect" }));

    await waitFor(() =>
      expect(sent).toEqual([
        { cmd: "set_phone_route", args: { on: true, network: HOME_NETWORK.id, port: null } },
      ]),
    );
    expect(await within(page).findByText("On. It listens once you pair a phone.")).toBeVisible();
  });

  it("chooses no network for the person where there is more than one", async () => {
    now = { ...now, route: { ...OFF, networks: [HOME_NETWORK, VPN] } };
    const page = await phonesPage();
    await within(page).findByText("Off. This machine listens for no phone.");

    await userEvent.click(within(page).getByRole("switch", { name: "Let phones connect" }));

    await waitFor(() =>
      expect(sent).toEqual([
        { cmd: "set_phone_route", args: { on: true, network: null, port: null } },
      ]),
    );
  });

  it("refuses a port out of its bounds in its row, and writes nothing", async () => {
    const page = await phonesPage();
    const port = await within(page).findByRole("textbox", { name: "Port" });
    await waitFor(() => expect(port).toHaveValue("47810"));

    await userEvent.clear(port);
    await userEvent.type(port, "80");
    await userEvent.tab();

    expect(
      await within(page).findByText("Nothing was changed: choose a port from 1024 to 65535."),
    ).toBeVisible();
    expect(sent).toEqual([]);
  });

  it("removes a phone only once the person says so", async () => {
    now = {
      ...now,
      route: ON,
      phones: [
        { device: "01JB", name: "Sam's iPhone", paired_at: 5, last_seen: null, linked: true },
      ],
    };
    const page = await phonesPage();

    await userEvent.click(await within(page).findByRole("button", { name: "Remove Sam's iPhone" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove Sam's iPhone?" });
    expect(sent).toEqual([]);
    await userEvent.click(within(asked).getByRole("button", { name: "Remove phone" }));

    await waitFor(() => expect(sent).toEqual([{ cmd: "remove_phone", args: { device: "01JB" } }]));
    expect(await within(page).findByText("No phone is paired yet.")).toBeVisible();
  });
});

describe("Pair a phone", () => {
  async function pairing() {
    now = { ...now, route: ON };
    const page = await phonesPage();
    await waitFor(() =>
      expect(within(page).getByRole("button", { name: "Pair a phone…" })).toBeEnabled(),
    );
    await userEvent.click(within(page).getByRole("button", { name: "Pair a phone…" }));
    return screen.findByRole("dialog", { name: "Pair a phone" });
  }

  it("draws a code, then asks for the phone's number, and pairs it", async () => {
    const dialog = await pairing();
    expect(
      await within(dialog).findByRole("img", { name: "Pairing code to scan with your phone" }),
    ).toBeVisible();
    // The code is in no text of the page.
    expect(document.body.innerHTML).not.toContain("PURLIS-PAIR");
    expect(within(dialog).getByRole("button", { name: /Pair phone/ })).toBeDisabled();

    now = { ...now, pairing: { ...LIVE, used: true, waiting: "Sam's iPhone" } };
    const number = await within(dialog).findByRole(
      "textbox",
      { name: "Number on the phone" },
      { timeout: 3_000 },
    );
    expect(within(dialog).queryByRole("img")).toBeNull();
    // The window kept nothing of it to draw again.
    now = { ...now, pairing: { ...LIVE, waiting: "Sam's iPhone" } };
    await new Promise((passed) => setTimeout(passed, 1_200));
    expect(within(dialog).queryByRole("img")).toBeNull();
    await userEvent.type(number, "123 456");
    await userEvent.click(within(dialog).getByRole("button", { name: /Pair phone/ }));

    await waitFor(() =>
      expect(sent).toContainEqual({ cmd: "confirm_phone", args: { number: "123456" } }),
    );
    expect(await within(dialog).findByText(/is paired with this machine/)).toBeVisible();
  });

  it("says why a wrong number ended it, and makes a new code only when asked", async () => {
    wrong = "that is not the number on the phone, so it was not paired";
    const dialog = await pairing();
    now = { ...now, pairing: { ...LIVE, used: true, waiting: "Sam's iPhone" } };
    const number = await within(dialog).findByRole(
      "textbox",
      { name: "Number on the phone" },
      { timeout: 3_000 },
    );
    await userEvent.type(number, "000000");
    await userEvent.click(within(dialog).getByRole("button", { name: /Pair phone/ }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(wrong);
    expect(commandsSent().filter((cmd) => cmd === "pair_phone")).toHaveLength(1);

    await userEvent.click(within(dialog).getByRole("button", { name: "New code" }));
    await waitFor(() =>
      expect(commandsSent().filter((cmd) => cmd === "pair_phone")).toHaveLength(2),
    );
  });

  it("ends the code as it is closed", async () => {
    const dialog = await pairing();
    await within(dialog).findByRole("img");

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    await waitFor(() => expect(commandsSent()).toContain("cancel_phone_pairing"));
  });
});

describe("what the route says of itself", () => {
  it("names each thing in its way, with what to do", () => {
    expect(routeSaid({ ...ON, trouble: "port_taken" }, 1)).toContain("Choose another port");
    expect(routeSaid({ ...ON, trouble: "another_network" }, 1)).toContain("another network");
    expect(routeSaid({ ...ON, listening: ["192.168.8.23:47810"] }, 1)).toBe(
      "Listening on 192.168.8.23:47810.",
    );
  });

  it("says how long ago in one unit", () => {
    expect(agoSaid(20)).toBe("Less than a minute ago");
    expect(agoSaid(60)).toBe("1 minute ago");
    expect(agoSaid(3 * 3600)).toBe("3 hours ago");
    expect(agoSaid(49 * 3600)).toBe("2 days ago");
  });
});
