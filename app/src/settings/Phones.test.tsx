// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "../App";
import type {
  ChatFromBefore,
  HeldBack,
  PhonePairingShown,
  PhoneRouteShown,
  PhoneShown,
  PhonesShown,
} from "../bindings";
import { SETTLE_MS } from "../noticeSettle";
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
  reads_only: false,
  tried: 0,
  ended: null,
};

const PHONE: PhoneShown = {
  device: "01JB",
  name: "Sam's iPhone",
  paired_at: 5,
  last_seen: null,
  linked: true,
  approves: { with: "old_key", until: Date.UTC(2027, 0, 25, 12) / 1000 },
  waiting_key: null,
};
/** What `settle_phone_key` refuses with, if it does, and what the phones are from then on. */
let settled: { why: string; phones: PhoneShown[] } | undefined;
/** What `settle_phone_key` waits on before it answers, if it does. */
let held: Promise<null> | undefined;

let now: PhonesShown;
/** The open chats a phone is shown the conversation of only, and what a press on one refuses with. */
let older: ChatFromBefore[];
let notShown: string | undefined;
/** What phones are shown less for, and what the press that ends it refuses with. */
let heldBack: HeldBack | null;
let notEnded: string | undefined;
/** How often they were read. */
let reads: number;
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
  held = undefined;
  sent = [];
  wrong = undefined;
  settled = undefined;
  older = [];
  reads = 0;
  notShown = undefined;
  heldBack = null;
  notEnded = undefined;
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      if (cmd === "plane_at_launch") return { plane: null, from: null, why: "no plane here" };
      if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
      if (cmd === "planes_to_restore") return { windows: [], dropped: [], gone: [] };
      if (cmd === "this_machine") return { projects: [], dropped: [], forgetful: null };
      if (cmd === "update_channel") return "stable";
      if (cmd === "phones_shown") return structuredClone(now);
      if (cmd === "chats_from_before") {
        reads += 1;
        return structuredClone(older);
      }
      if (cmd === "phones_held_back") return structuredClone(heldBack);
      if (cmd === "show_phones_again") {
        sent.push({ cmd, args: a });
        if (notEnded !== undefined) throw notEnded;
        heldBack = null;
        return null;
      }
      if (cmd === "show_chat_on_phones") {
        sent.push({ cmd, args: a });
        if (notShown !== undefined) throw notShown;
        older = older.map((one) =>
          one.chat === a.chat ? { ...one, shown: a.whole as boolean } : one,
        );
        return null;
      }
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
      if (cmd === "settle_phone_key") {
        sent.push({ cmd, args: a });
        if (settled !== undefined) {
          now = { ...now, phones: settled.phones };
          throw settled.why;
        }
        now = {
          ...now,
          phones: now.phones.map((one) => ({
            ...one,
            approves: a.useIt === true ? { with: "face_id", until: null } : one.approves,
            waiting_key: null,
          })),
        };
        return held ?? null;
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
  vi.useRealTimers();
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
      phones: [PHONE],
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

describe("what phones aren't shown", () => {
  const HELD: HeldBack = {
    read: "as-it-was-read",
    cause: "what-it-is-for",
    from_before: true,
    chats: [
      { name: "Docs", project: "website", asks_only: false },
      { name: "Footer", project: "website", asks_only: true },
    ],
    projects: ["website"],
    not_open: 0,
    every_project: false,
    older_host: false,
    another_app: false,
  };
  const asks = async (page: HTMLElement) => {
    await userEvent.click(await within(page).findByRole("button", { name: "Show again…" }));
    return screen.findByRole("alertdialog", { name: "Let phones read these chats?" });
  };

  it("says where that is nothing, and offers no press", async () => {
    const page = await phonesPage();
    expect(await within(page).findByText("Nothing is held back.")).toBeVisible();
    expect(within(page).queryByRole("button", { name: "Show again…" })).toBeNull();
  });

  it("asks first, naming each chat, what is read of it and what may come with it", async () => {
    heldBack = HELD;
    const page = await phonesPage();
    expect(await within(page).findByText(/from before, such as “Docs”\./)).toBeVisible();

    const asked = await asks(page);

    const named = within(asked)
      .getAllByRole("listitem")
      .map((one) => one.textContent);
    expect(named).toEqual([
      "Docs in website: what it says, shows and asks",
      "Footer in website: what it asks",
    ]);
    expect(
      within(asked).getByText(/that secret may reach your paired phones as it is/),
    ).toBeVisible();
    expect(within(asked).getByText(/any chat from before that you open later too/)).toBeVisible();
    // A screen reader says all of it with the question.
    expect(asked).toHaveAccessibleDescription(
      /as it is\..*Docs in website: .*Footer in website: .*open later too\./,
    );
    expect(sent).toEqual([]);
  });

  it("starts on Cancel, and Return there changes nothing", async () => {
    heldBack = HELD;
    const page = await phonesPage();
    const asked = await asks(page);
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Cancel" })).toHaveFocus(),
    );

    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(sent).toEqual([]);
    expect(within(page).getByRole("button", { name: "Show again…" })).toBeVisible();
  });

  it("shows them again by a press on its answer, for what was asked about", async () => {
    heldBack = HELD;
    const page = await phonesPage();
    const asked = await asks(page);

    await userEvent.click(within(asked).getByRole("button", { name: "Show on phones" }));

    expect(await within(page).findByText("Phones are shown these chats again.")).toBeVisible();
    expect(sent).toEqual([{ cmd: "show_phones_again", args: { read: "as-it-was-read" } }]);
    expect(within(page).queryByRole("button", { name: "Show again…" })).toBeNull();

    // More is held back since: that they are shown is not so any more.
    heldBack = HELD;
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    document.dispatchEvent(new Event("visibilitychange"));
    hidden.mockRestore();
    document.dispatchEvent(new Event("visibilitychange"));
    expect(await within(page).findByRole("button", { name: "Show again…" })).toBeVisible();
    expect(within(page).queryByText("Phones are shown these chats again.")).toBeNull();
  });

  it("says why a press did nothing, and keeps it there", async () => {
    heldBack = HELD;
    notEnded = "Nothing was changed: this has changed since it was shown.";
    const page = await phonesPage();
    const asked = await asks(page);

    await userEvent.click(within(asked).getByRole("button", { name: "Show on phones" }));

    expect(await within(page).findByText(notEnded)).toBeVisible();
    expect(within(page).getByRole("button", { name: "Show again…" })).toBeVisible();
  });

  it("offers no press where an older session host runs", async () => {
    heldBack = { ...HELD, older_host: true };
    const page = await phonesPage();
    expect(await within(page).findByText(/until that host restarts\./)).toBeVisible();
    expect(within(page).queryByRole("button", { name: "Show again…" })).toBeNull();
  });

  it("offers no press where another purlis runs", async () => {
    heldBack = { ...HELD, another_app: true };
    const page = await phonesPage();
    expect(await within(page).findByText(/Quit both, then start one\./)).toBeVisible();
    expect(within(page).queryByRole("button", { name: "Show again…" })).toBeNull();
  });
});

describe("the chats from before what purlis knows of their secrets", () => {
  const OLDER: ChatFromBefore[] = [
    {
      plane: "/p/website",
      session: 3,
      chat: "c3",
      name: "Footer links",
      project: "website",
      shown: false,
    },
    {
      plane: "/p/website",
      session: 7,
      chat: "c7",
      name: "Release notes",
      project: "website",
      shown: false,
    },
  ];
  /** The chats of the list, from the top. */
  const rows = (page: HTMLElement) =>
    within(within(page).getByRole("table", { name: "Older chats" }))
      .getAllByRole("rowheader")
      .map((one) => one.textContent);
  /** Reads the list again, as its beat does: the window is shown again. */
  const readAgain = async () => {
    const before = reads;
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    document.dispatchEvent(new Event("visibilitychange"));
    hidden.mockRestore();
    document.dispatchEvent(new Event("visibilitychange"));
    await waitFor(() => expect(reads).toBeGreaterThan(before));
    await act(async () => {});
  };
  const press = (page: HTMLElement, name: string) =>
    within(page).findByRole("button", { name: `Show on phones: ${name}` });

  it("says where there are none", async () => {
    const page = await phonesPage();
    expect(await within(page).findByText("No open chat is an older one.")).toBeVisible();
  });

  it("lets phones be shown the one pressed and no other, and takes it back, in its place", async () => {
    vi.useFakeTimers({ toFake: ["performance"] });
    older = OLDER;
    const page = await phonesPage();
    const first = await press(page, "Footer links");
    expect(sent).toEqual([]);

    await userEvent.click(first);

    expect(await within(page).findByText("Phones now show all of Footer links.")).toBeVisible();
    const args = { plane: "/p/website", session: 3, chat: "c3" };
    expect(sent).toEqual([{ cmd: "show_chat_on_phones", args: { ...args, whole: true } }]);
    const back = await within(page).findByRole("button", { name: "Stop showing: Footer links" });
    expect(back).toHaveFocus();
    expect(await press(page, "Release notes")).toBeVisible();
    expect(rows(page)).toEqual(["Footer links", "Release notes"]);

    act(() => vi.advanceTimersByTime(SETTLE_MS + 1));
    await userEvent.click(back);

    expect(
      await within(page).findByText("Phones now show only the conversation of Footer links."),
    ).toBeVisible();
    expect(sent.at(-1)?.args).toEqual({ ...args, whole: false });
    expect(await press(page, "Footer links")).toBeVisible();
  });

  describe.each(["pointer", "keyboard"])("pressed twice by the %s", (by) => {
    const pressIt = async (button: HTMLElement) => {
      if (by === "pointer") await userEvent.click(button);
      else {
        act(() => button.focus());
        await userEvent.keyboard("{Enter}");
      }
    };

    it.each([
      {
        from: "Stop showing",
        to: "Show on phones",
        shown: true,
        said: "Phones now show only the conversation of Footer links.",
        next: "Press Show on phones to show all of it.",
      },
      {
        from: "Show on phones",
        to: "Stop showing",
        shown: false,
        said: "Phones now show all of Footer links.",
        next: "Press Stop showing to take it back.",
      },
    ])("acts on $from once, and on $to once it was there to read", async (one) => {
      vi.useFakeTimers({ toFake: ["performance"] });
      older = [{ ...OLDER[0], shown: one.shown }, OLDER[1]];
      const page = await phonesPage();
      const button = await within(page).findByRole("button", {
        name: `${one.from}: Footer links`,
      });

      await pressIt(button);
      // The core has answered: the other press stands in its place, and is no longer held.
      await waitFor(() => expect(button).toHaveAccessibleName(`${one.to}: Footer links`));
      await waitFor(() => expect(button).not.toHaveAttribute("aria-disabled", "true"));
      await pressIt(button);

      expect(sent.map(({ args }) => args.whole)).toEqual([!one.shown]);
      expect(
        await within(page).findByText(
          `${one.said} The button had just changed, so your last press did nothing. ${one.next}`,
        ),
      ).toBeVisible();
      expect(button).toHaveAccessibleName(`${one.to}: Footer links`);

      act(() => vi.advanceTimersByTime(SETTLE_MS + 1));
      await pressIt(button);
      await waitFor(() =>
        expect(sent.map(({ args }) => args.whole)).toEqual([!one.shown, one.shown]),
      );
    });
  });

  const HELD = /^Phones now show all of Footer links\. The button had just changed, so your last/;
  /** The list read again finds Footer links shown whole, with no press here. */
  const shownElsewhere = async (page: HTMLElement) => {
    older = older.map((one) => (one.chat === "c3" ? { ...one, shown: true } : one));
    await readAgain();
    return within(page).findByRole("button", { name: "Stop showing: Footer links" });
  };

  it.each([
    { does: "holds", when: "just before", after: SETTLE_MS - 1, whole: [true], said: HELD },
    {
      does: "acts on",
      when: "just after",
      after: SETTLE_MS + 1,
      whole: [true, false],
      said: "Phones now show only the conversation of Footer links.",
    },
  ])("$does a press $when the row has settled", async ({ after, whole, said }) => {
    vi.useFakeTimers({ toFake: ["performance"] });
    older = OLDER;
    const page = await phonesPage();
    await userEvent.click(await press(page, "Footer links"));
    const back = await within(page).findByRole("button", { name: "Stop showing: Footer links" });
    await waitFor(() => expect(back).not.toHaveAttribute("aria-disabled", "true"));

    act(() => vi.advanceTimersByTime(after));
    await userEvent.click(back);

    expect(await within(page).findByText(said)).toBeVisible();
    expect(sent.map(({ args }) => args.whole)).toEqual(whole);
  });

  it("holds nothing after a press that was refused, as the row did not change", async () => {
    vi.useFakeTimers({ toFake: ["performance"] });
    older = OLDER;
    const why = "Nothing was changed: that chat is busy.";
    notShown = why;
    const page = await phonesPage();
    const button = await press(page, "Footer links");
    await userEvent.click(button);
    expect(await within(page).findByText(why)).toBeVisible();
    await waitFor(() => expect(button).not.toHaveAttribute("aria-disabled", "true"));

    notShown = undefined;
    await userEvent.click(button);

    expect(await within(page).findByText("Phones now show all of Footer links.")).toBeVisible();
    expect(sent.map(({ args }) => args.whole)).toEqual([true, true]);
  });

  it("holds a press on a row that changed as the list was read again", async () => {
    vi.useFakeTimers({ toFake: ["performance"] });
    older = OLDER;
    const page = await phonesPage();
    await press(page, "Footer links");
    const back = await shownElsewhere(page);

    await userEvent.click(back);

    expect(await within(page).findByText(HELD)).toBeVisible();
    expect(sent).toEqual([]);
  });

  it("says a held press again when the next one is held too", async () => {
    vi.useFakeTimers({ toFake: ["performance"] });
    older = OLDER;
    const page = await phonesPage();
    await press(page, "Footer links");
    const back = await shownElsewhere(page);
    await userEvent.click(back);
    const region = (await within(page).findByText(HELD)).closest('[role="status"]');
    if (region === null) throw new Error("the line is in no status region");
    const line = region.textContent;
    const heard: (string | null)[] = [];
    const observer = new MutationObserver(() => heard.push(region.textContent));
    observer.observe(region, { childList: true, characterData: true, subtree: true });

    await userEvent.click(back);

    await waitFor(() => expect(heard).toEqual([line]));
    observer.disconnect();
  });

  it.each([
    { does: "keeps", row: "another row", refusedOn: "Release notes", left: 1 },
    { does: "clears", row: "the same row", refusedOn: "Footer links", left: 0 },
  ])("$does why a press on $row was refused as it holds one", async ({ refusedOn, left }) => {
    vi.useFakeTimers({ toFake: ["performance"] });
    older = OLDER;
    const why = "Nothing was changed: that chat has closed.";
    notShown = why;
    const page = await phonesPage();
    await userEvent.click(await press(page, refusedOn));
    expect(await within(page).findByText(why)).toBeVisible();
    const back = await shownElsewhere(page);

    await userEvent.click(back);

    expect(await within(page).findByText(HELD)).toBeVisible();
    expect(within(page).queryAllByText(why)).toHaveLength(left);
  });

  it.each(["pointer", "keyboard"])("moves no row while the %s is in the list", async (held) => {
    older = OLDER;
    const page = await phonesPage();
    const aimed = await press(page, "Release notes");
    if (held === "pointer") await userEvent.hover(aimed);
    else act(() => aimed.focus());

    // The first one closed, and another chat came before both.
    older = [{ ...OLDER[1], session: 9, chat: "c9", name: "Search page" }, OLDER[1]];
    await readAgain();

    expect(rows(page)).toEqual(["Footer links", "Release notes", "Search page"]);
    expect(await press(page, "Release notes")).toBe(aimed);

    // Left alone, it is as the core says.
    if (held === "pointer") await userEvent.unhover(aimed);
    else act(() => aimed.blur());
    await readAgain();
    expect(rows(page)).toEqual(["Search page", "Release notes"]);
  });

  it("says why a press did nothing", async () => {
    older = OLDER;
    notShown = "Nothing was changed: that chat has closed.";
    const page = await phonesPage();

    await userEvent.click(await press(page, "Release notes"));

    expect(
      await within(page).findByText("Nothing was changed: that chat has closed."),
    ).toBeVisible();
    expect(within(page).queryByText(/^Phones now show/)).toBeNull();
  });
});

describe("a phone's new key", () => {
  const at = (hour: number, minute: number) =>
    Math.floor(new Date().setHours(hour, minute, 0, 0) / 1000);
  const time = (seconds: number) =>
    new Date(seconds * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const WAITING: PhoneShown = {
    ...PHONE,
    waiting_key: { key: "aa", with: "face_id", given_at: at(0, 5) },
  };
  const inTheList = async () => {
    const page = await phonesPage();
    return {
      page,
      row: await within(page).findByRole("group", { name: "New key from Sam's iPhone" }),
    };
  };

  it("says what each phone approves with, and offers no press where no key waits", async () => {
    now = {
      ...now,
      route: ON,
      phones: [
        PHONE,
        { ...PHONE, device: "2", name: "Two", approves: { with: "touch_id", until: null } },
        { ...PHONE, device: "3", name: "Three", approves: { with: "nothing", until: null } },
      ],
    };
    const page = await phonesPage();
    expect(
      await within(page).findByText("Approves until 25 January, then reading only"),
    ).toBeVisible();
    expect(within(page).getByText("Approves with Touch ID")).toBeVisible();
    expect(within(page).getByText("Reading only")).toBeVisible();
    expect(within(page).queryByRole("button", { name: /Use this key/ })).toBeNull();
  });

  it("is used by the keyboard, by the key the row was drawn with", async () => {
    now = { ...now, route: ON, phones: [WAITING] };
    const { page, row } = await inTheList();
    expect(row).toHaveTextContent(
      `Sam's iPhone made a new key at ${time(at(0, 5))}, so that it approves with Face ID only.`,
    );

    within(row).getByRole("button", { name: "Use this key for Sam's iPhone" }).focus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() =>
      expect(sent).toEqual([
        { cmd: "settle_phone_key", args: { device: "01JB", key: "aa", useIt: true } },
      ]),
    );
    expect(await within(page).findByText("Approves with Face ID")).toBeVisible();
    expect(within(page).queryByRole("group", { name: "New key from Sam's iPhone" })).toBeNull();
  });

  it("is named in its row by its phone and the start of its hash", async () => {
    const key = "3f9a12bc45de".padEnd(64, "0");
    now = {
      ...now,
      route: ON,
      phones: [{ ...WAITING, waiting_key: { key, with: "face_id", given_at: at(0, 5) } }],
    };
    const { row } = await inTheList();
    const hash = within(row).getByText("3f9a12bc45de");
    expect(hash).toBeVisible();
    expect(hash.closest("p")).toHaveTextContent("New key from Sam's iPhone: 3f9a12bc45de");
    expect(row).not.toHaveTextContent(key);
  });

  it("shows only the button pressed at work, and takes no press on either until it is done", async () => {
    let done: (it: null) => void = () => undefined;
    held = new Promise((settle) => {
      done = settle;
    });
    now = { ...now, route: ON, phones: [WAITING] };
    const { page, row } = await inTheList();
    const use = within(row).getByRole("button", { name: "Use this key for Sam's iPhone" });
    const drop = within(row).getByRole("button", { name: "Don't use it for Sam's iPhone" });
    await userEvent.click(use);
    await waitFor(() => expect(use).toHaveAttribute("aria-busy", "true"));
    await waitFor(() => expect(use.querySelector(".spinning")).not.toBeNull());
    expect(drop).toHaveAttribute("aria-disabled", "true");
    expect(drop).not.toHaveAttribute("aria-busy");
    await userEvent.click(drop);
    await userEvent.click(use);
    expect(sent).toHaveLength(1);
    done(null);
    await waitFor(() =>
      expect(within(page).queryByRole("group", { name: "New key from Sam's iPhone" })).toBeNull(),
    );
  });

  it("is dropped by Don't use it, and the phone approves as it did", async () => {
    now = { ...now, route: ON, phones: [WAITING] };
    const { page, row } = await inTheList();

    within(row).getByRole("button", { name: "Don't use it for Sam's iPhone" }).focus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() =>
      expect(sent).toEqual([
        { cmd: "settle_phone_key", args: { device: "01JB", key: "aa", useIt: false } },
      ]),
    );
    await waitFor(() =>
      expect(within(page).queryByRole("group", { name: "New key from Sam's iPhone" })).toBeNull(),
    );
    expect(within(page).getByText("Approves until 25 January, then reading only")).toBeVisible();
  });

  it("says that the key changed where the press came too late, and presses nothing by itself", async () => {
    now = { ...now, route: ON, phones: [WAITING] };
    const newer = { key: "bb", with: "face_id" as const, given_at: at(0, 20) };
    settled = {
      why: "this phone's new key changed",
      phones: [{ ...WAITING, waiting_key: newer }],
    };
    const { row } = await inTheList();

    await userEvent.click(within(row).getByRole("button", { name: /Use this key/ }));

    expect(await within(row).findByRole("alert")).toHaveTextContent(
      `This phone's new key changed at ${time(at(0, 20))}. Check your iPhone, then press again.`,
    );
    expect(sent).toHaveLength(1);

    settled = undefined;
    await userEvent.click(within(row).getByRole("button", { name: /Use this key/ }));
    await waitFor(() => expect(sent.at(-1)?.args).toMatchObject({ key: "bb", useIt: true }));
  });

  it("says why any other press was refused", async () => {
    now = { ...now, route: ON, phones: [WAITING] };
    settled = { why: "purlis could not write the phone records", phones: [WAITING] };
    const { page, row } = await inTheList();

    await userEvent.click(within(row).getByRole("button", { name: /Use this key/ }));

    expect(await within(page).findByText("purlis could not write the phone records")).toBeVisible();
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

  it("says that a phone with no Face ID or Touch ID would read here and not approve", async () => {
    const dialog = await pairing();
    now = {
      ...now,
      pairing: { ...LIVE, used: true, waiting: "Sam's iPhone", reads_only: true },
    };
    expect(
      await within(dialog).findByText("This phone can read here, and can't approve.", undefined, {
        timeout: 3_000,
      }),
    ).toBeVisible();
    expect(within(dialog).getByRole("textbox", { name: "Number on the phone" })).toBeVisible();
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
