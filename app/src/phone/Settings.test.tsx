// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The phone's Settings (#10101): how each paired computer stands, whose pairing a press removes,
 *  and what a removal is said to do. Its look, keyboard and axe are its stories'. */
import type { ComponentProps } from "react";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  computersSaid,
  heardSaid,
  PhoneSettings,
  removalSaid,
  type PairedComputer,
} from "./Settings";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const STUDIO: PairedComputer = {
  id: "studio",
  name: "Studio Mac",
  address: "192.168.8.23",
  standing: { is: "reached" },
};
const LAPTOP: PairedComputer = {
  id: "laptop",
  name: "Work laptop",
  address: "192.168.8.40",
  standing: { is: "not_shown" },
};

function settings(given: Partial<ComponentProps<typeof PhoneSettings>> = {}) {
  const onRemove = vi.fn();
  const onAdd = vi.fn();
  const onLook = vi.fn();
  render(
    <PhoneSettings
      computers={[STUDIO, LAPTOP]}
      onRemove={onRemove}
      onAdd={onAdd}
      look="phone"
      onLook={onLook}
      version="0.1.0"
      protocol="1.6"
      {...given}
    />,
  );
  return { onRemove, onAdd, onLook, user: userEvent.setup() };
}

const computer = (name: string) => within(screen.getByRole("group", { name }));

describe("the phone's Settings", () => {
  it("lists each paired computer with how it stands and its own Remove pairing", () => {
    settings();
    expect(screen.getByRole("heading", { name: "Computers" })).toBeInTheDocument();
    expect(computer("Studio Mac").getByText("Reached · heard just now")).toBeInTheDocument();
    expect(
      computer("Work laptop").getByText("Paired · its chats aren't shown"),
    ).toBeInTheDocument();
    for (const name of ["Studio Mac", "Work laptop"])
      expect(
        computer(name).getByRole("button", { name: `Remove pairing with ${name}…` }),
      ).toBeInTheDocument();
  });

  it("removes only the pairing it was asked to, once it is confirmed", async () => {
    const { onRemove, user } = settings();
    await user.click(screen.getByRole("button", { name: "Remove pairing with Work laptop…" }));
    const asked = await screen.findByRole("alertdialog", {
      name: "Remove the pairing with Work laptop?",
    });
    expect(asked).toHaveTextContent("Your other computer stays paired.");
    expect(onRemove).not.toHaveBeenCalled();
    await user.click(within(asked).getByRole("button", { name: "Remove pairing" }));
    expect(onRemove.mock.calls).toEqual([["laptop"]]);
  });

  it("says a locked home still lists this phone once the pairing is removed here", async () => {
    const { user } = settings({ computers: [{ ...STUDIO, standing: { is: "locked" } }] });
    expect(computer("Studio Mac").getByText("Locked")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove pairing…" }));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "It is locked, so it still lists this phone until someone removes it there",
    );
  });

  it("says a computer it isn't linked to keeps this phone until it is removed there", async () => {
    const { user } = settings();
    await user.click(screen.getByRole("button", { name: "Remove pairing with Work laptop…" }));
    const asked = await screen.findByRole("alertdialog");
    expect(asked).toHaveTextContent("remove this phone there too");
    expect(asked).not.toHaveTextContent("Work laptop removes this phone");
  });

  it("removes nothing while another removal is under way", async () => {
    const { user } = settings({ removing: "laptop" });
    // Which one, then what is under way there.
    const busy = screen.getByRole("button", {
      name: "Remove pairing with Work laptop… Removing pairing…",
    });
    expect(busy).toHaveAttribute("aria-busy", "true");
    expect(busy).toHaveTextContent("Removing pairing…");
    await user.click(screen.getByRole("button", { name: "Remove pairing with Studio Mac…" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("says one computer's chats are shown at a time, and which one's", () => {
    settings();
    expect(
      screen.getByText(/shows one computer's chats at a time, now those on Studio Mac\./),
    ).toBeInTheDocument();
  });

  it("names a computer by its address until it has said its name", () => {
    settings({ computers: [{ ...STUDIO, name: undefined }] });
    expect(screen.getByRole("heading", { name: "Your computer" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Computer at 192.168.8.23" })).toBeInTheDocument();
  });

  it("tells two computers of one name apart, wherever it names one", async () => {
    const { onRemove, user } = settings({
      computers: [STUDIO, { ...LAPTOP, name: "Studio Mac" }],
    });
    for (const one of ["Studio Mac (192.168.8.23)", "Studio Mac (192.168.8.40)"])
      expect(computer(one).getByText(one)).toBeInTheDocument();
    expect(screen.getByText(/now those on Studio Mac \(192\.168\.8\.23\)\./)).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Remove pairing with Studio Mac (192.168.8.40)…" }),
    );
    const asked = await screen.findByRole("alertdialog", {
      name: "Remove the pairing with Studio Mac (192.168.8.40)?",
    });
    expect(asked).toHaveTextContent("This phone forgets Studio Mac (192.168.8.40).");
    await user.click(within(asked).getByRole("button", { name: "Remove pairing" }));
    expect(onRemove.mock.calls).toEqual([["laptop"]]);
  });

  it("tells computers apart by their ids where their addresses are the same too", () => {
    const at = (id: string, name?: string) => ({ id, name, address: "192.168.8.23" });
    expect([
      ...computersSaid([
        at("01J9HME0000000000000AAAAAA", "Studio Mac"),
        at("01J9HME0000000000000BBBBBB", "studio mac"),
        at("01J9HME0000000000000CCCCCC"),
      ]).values(),
    ]).toEqual([
      "Studio Mac (192.168.8.23), ID AAAAAA",
      "studio mac (192.168.8.23), ID BBBBBB",
      "Computer at 192.168.8.23",
    ]);
  });

  it("never lets one computer's name pass for another's name and address", () => {
    const said = [
      ...computersSaid([
        STUDIO,
        { ...LAPTOP, name: "Studio Mac" },
        { id: "third", name: "Studio Mac (192.168.8.40)", address: "192.168.8.50" },
      ]).values(),
    ];
    expect(new Set(said).size).toBe(3);
    expect(said[0]).toBe("Studio Mac (192.168.8.23)");
    expect(said[1]).toBe("Studio Mac (192.168.8.40), ID laptop");
  });

  it("keeps how long ago a computer out of reach was heard true as time passes", () => {
    vi.useFakeTimers({ now: 1_000_000_000 });
    settings({
      computers: [{ ...STUDIO, standing: { is: "away", heard: 1_000_000_000 - 12 * 60_000 } }],
    });
    expect(screen.getByText("Out of reach · heard 12 min ago")).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(60_000));
    expect(screen.getByText("Out of reach · heard 13 min ago")).toBeInTheDocument();
  });

  it("offers the three themes, and says the version and the client protocol", async () => {
    const { onLook, user } = settings();
    await user.click(screen.getByRole("button", { name: /Theme/ }));
    const options = within(await screen.findByRole("listbox")).getAllByRole("option");
    expect(options.map((one) => one.textContent)).toEqual([
      "Same as the phone",
      "Purlis",
      "Purlis Classic",
    ]);
    await user.click(options[2]);
    expect(onLook.mock.calls).toEqual([["classic"]]);
    const about = screen.getByRole("region", { name: "About" });
    expect(about).toHaveTextContent("Version0.1.0");
    expect(about).toHaveTextContent("Client protocol1.6");
  });

  it("adds a computer, and says what the last removal came to", async () => {
    const { onAdd, user } = settings({ said: removalSaid("not_reached", "Work laptop") });
    expect(
      screen.getByText(
        /^This phone forgot Work laptop, but couldn't reach it\. Remove this phone there too/,
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add a computer" }));
    expect(onAdd).toHaveBeenCalledOnce();
  });

  it("counts how long ago in minutes, hours, then days", () => {
    const now = 1_000_000_000_000;
    const ago = (minutes: number) => heardSaid(now - minutes * 60_000, now);
    expect([ago(0), ago(-5), ago(59), ago(60), ago(23 * 60 + 59), ago(48 * 60)]).toEqual([
      "just now",
      "just now",
      "59 min ago",
      "1 h ago",
      "23 h ago",
      "2 d ago",
    ]);
  });
});
