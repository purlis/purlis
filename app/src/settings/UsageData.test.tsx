// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { LiveRow, ShownWhile } from "./SettingsTab";
import type { LiveSetting } from "./groups";
import { usageDataGroup } from "./usageData";
import { answerHere } from "./usageDataHere";
import { ID, OLD_ID, SENT, standIn, usage, WAITING, type Core } from "./usageDataHere.testkit";

/**
 * **You › Usage data** (#10708, spec #10702): the answer, what waits, every send and Delete my
 * data, over a core with a test recipient, since no build has a real one yet.
 */
afterEach(() => {
  cleanup();
  clearMocks();
});

function open(core: Partial<Core>): Core {
  const stood = standIn(core);
  render(
    <>
      {usageDataGroup().settings.map((one) => (
        <ShownWhile key={one.id} useShown={(one as LiveSetting).useShown}>
          <LiveRow setting={one as LiveSetting} />
        </ShownWhile>
      ))}
    </>,
  );
  return stood;
}

const radio = (name: string) => screen.getByRole("radio", { name });
const chosen = (name: string) => waitFor(() => expect(radio(name)).toBeChecked());
const settled = () => waitFor(() => expect(screen.queryByText("Reading usage data…")).toBeNull());
const bytesIn = (dialog: HTMLElement, label: string) =>
  within(dialog).getByRole("figure", { name: label }).querySelector("code")?.textContent;

describe("the answer about usage data in Settings", () => {
  it("says what is sent, to whom and for which company, in the ticket's words", async () => {
    open({ usage: usage("not_answered") });
    await settled();
    expect(
      screen.getByText(
        "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions. It goes to PostHog in the EU, for EasyDMARC, Inc., under a random ID for this device.",
      ),
    ).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/anonymous/i);
  });

  it("chooses nothing for someone who has not answered, and keeps a yes", async () => {
    const core = open({ usage: usage("not_answered") });
    await settled();
    expect(radio("Send")).not.toBeChecked();
    expect(radio("Don't send")).not.toBeChecked();

    await userEvent.click(radio("Send"));

    await chosen("Send");
    expect(core.answers).toEqual([true]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("asks again after a yes to other terms, with nothing chosen", async () => {
    open({ usage: usage("other_terms", { id: ID }) });
    expect(await screen.findByText(/has changed since you said yes/)).toBeInTheDocument();
    expect(radio("Send")).not.toBeChecked();
    expect(radio("Send")).toBeEnabled();
  });

  it("shows what this machine still holds, and why, when an answer cannot be kept", async () => {
    open({ usage: usage("yes", { id: ID }), fails: "The disk is full." });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    expect(await screen.findByText(/The disk is full\./)).toBeInTheDocument();
    await chosen("Send");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("claims nothing about what was sent when it could not be read", async () => {
    open({ unread: "The file is not readable." });
    expect(await screen.findAllByText(/The file is not readable\./)).not.toHaveLength(0);
    expect(screen.queryByText("Nothing is waiting to be sent.")).not.toBeInTheDocument();
    expect(screen.queryByText(/Nothing has been sent/)).not.toBeInTheDocument();
  });
});

describe("why nothing is sent", () => {
  it("says a build with no recipient cannot send, and takes no yes", async () => {
    open({ usage: usage("no_recipient") });
    expect(await screen.findByText("This build cannot send usage data")).toBeInTheDocument();
    expect(radio("Send")).toBeDisabled();
  });

  it("names DO_NOT_TRACK over a yes, which can still be taken back", async () => {
    const core = open({ usage: usage("do_not_track", { id: ID }) });
    expect(await screen.findByText("Usage data is off")).toBeInTheDocument();
    expect(screen.getAllByText(/DO_NOT_TRACK is set where purlis was started/)[0]).toBeVisible();
    await chosen("Send");

    await userEvent.click(radio("Don't send"));

    await waitFor(() => expect(core.answers).toEqual([false]));
  });

  it("names DO_NOT_TRACK before any answer, and takes no yes under it", async () => {
    open({ usage: usage("not_answered", {}, true) });
    expect(await screen.findByText("Usage data is off")).toBeInTheDocument();
    expect(radio("Send")).toBeDisabled();
  });

  it("gives no reason while it sends, or after a no", async () => {
    for (const sends of ["yes", "said_no"] as const) {
      open({ usage: usage(sends) });
      await settled();
      expect(screen.queryByText(/DO_NOT_TRACK|cannot send|has changed/)).not.toBeInTheDocument();
      cleanup();
    }
  });
});

describe("what waits and what was sent", () => {
  it("opens the exact bytes that wait", async () => {
    open({ usage: usage("yes", { id: ID, waiting: WAITING }) });
    const list = await screen.findByRole("grid", { name: "Waiting to be sent" });
    await userEvent.click(within(list).getByRole("row"));
    const dialog = await screen.findByRole("dialog", { name: "Waiting to be sent" });
    expect(bytesIn(dialog, "Its exact bytes")).toBe(WAITING);
  });

  it("lists every send, newest first, and opens the exact bytes that left", async () => {
    open({ usage: usage("yes", { id: ID, sent: SENT }) });
    const list = await screen.findByRole("grid", { name: "Sent from this computer" });
    const rows = within(list).getAllByRole("row");
    expect(rows.map((row) => row.textContent)).toEqual([
      expect.stringContaining("No answer from a recording"),
      expect.stringContaining("Sent to a recording"),
      expect.stringContaining("a recording refused it"),
    ]);
    await userEvent.click(rows[1]);
    const dialog = await screen.findByRole("dialog");
    expect(bytesIn(dialog, "Its exact bytes")).toBe(SENT[1].bytes);
  });

  it("says so when nothing waits and nothing was sent", async () => {
    open({ usage: usage("yes", { id: ID }) });
    expect(await screen.findByText("Nothing is waiting to be sent.")).toBeInTheDocument();
    expect(screen.getByText("Nothing has been sent from this computer.")).toBeInTheDocument();
  });

  it("shows a sample's exact bytes before any answer", async () => {
    open({ usage: usage("not_answered") });
    await userEvent.click(await screen.findByRole("button", { name: "See exactly what's sent…" }));
    const dialog = await screen.findByRole("dialog", { name: "What usage data sends" });
    expect(bytesIn(dialog, "Usage data, with made-up values")).toBe(WAITING);
  });
});

describe("having what was sent deleted", () => {
  const button = () => screen.getByRole("button", { name: "Delete my data…" });

  it("gives every ID, a way to copy them and where to write, and turns nothing off", async () => {
    const user = userEvent.setup();
    const core = open({ usage: usage("yes", { id: ID, previous_ids: [OLD_ID], sent: SENT }) });
    await chosen("Send");
    await user.click(button());
    const dialog = await screen.findByRole("dialog", { name: "Delete my data" });
    expect(bytesIn(dialog, "Your IDs")).toBe(`${OLD_ID}\n${ID}`);
    await user.click(within(dialog).getByRole("button", { name: `Copy: ${OLD_ID}` }));
    expect(await navigator.clipboard.readText()).toBe(`${OLD_ID}\n${ID}`);
    expect(within(dialog).getByText("Write to")).toBeInTheDocument();
    expect(core.answers).toEqual([]);
  });

  it("is out of reach while this machine has no ID", async () => {
    open({ usage: usage("said_no") });
    await settled();
    expect(button()).toBeDisabled();
  });

  it("turns off at one press, then offers the deleted IDs until the offer is closed", async () => {
    const core = open({
      usage: usage("yes", { id: ID, previous_ids: [OLD_ID], waiting: WAITING, sent: SENT }),
    });
    await chosen("Send");

    await userEvent.click(radio("Don't send"));

    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(core.answers).toEqual([false]);
    expect(bytesIn(offer, "Your IDs")).toBe(`${OLD_ID}\n${ID}`);

    await userEvent.click(within(offer).getByRole("button", { name: "Close" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Nothing is waiting to be sent.")).toBeInTheDocument();
    // What was sent did leave: only the list of it is gone.
    expect(screen.queryByText(/Nothing has been sent/)).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(ID);
    expect(button()).toBeDisabled();
    // Held in memory alone: the window's own stores never had them.
    expect(JSON.stringify({ ...localStorage, ...sessionStorage })).not.toContain(ID);
  });

  it("keeps the offer for the next time Settings is drawn, where it was not closed", async () => {
    open({ usage: usage("yes", { id: ID }) });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    await screen.findByRole("dialog", { name: "Usage data is off" });
    cleanup();
    render(<LiveRow setting={usageDataGroup().settings[0] as LiveSetting} />);
    expect(await screen.findByRole("dialog", { name: "Usage data is off" })).toBeInTheDocument();
  });

  it("offers the IDs it had shown where a no was kept but not told", async () => {
    open({
      usage: usage("yes", { id: ID, previous_ids: [OLD_ID], sent: SENT }),
      keptButFails: "The sent list could not be deleted.",
    });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(bytesIn(offer, "Your IDs")).toBe(`${OLD_ID}\n${ID}`);
  });

  it("takes no Send while a no is being kept, so its offer never speaks over a yes", async () => {
    const core = open({ usage: usage("yes", { id: ID }) });
    await chosen("Send");
    void answerHere(false);
    await answerHere(true);
    await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(core.answers).toEqual([false]);
  });

  it("takes a no given while a yes is being kept", async () => {
    const core = open({ usage: usage("not_answered") });
    await settled();
    void answerHere(true);
    await answerHere(false);
    expect(core.answers).toEqual([true, false]);
    // The yes made an ID, so the no has one to offer.
    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(bytesIn(offer, "Your ID")).toBe(ID);
  });

  it("offers nothing after a no from someone who never had an ID", async () => {
    const core = open({ usage: usage("not_answered") });
    await settled();
    await userEvent.click(radio("Don't send"));
    await waitFor(() => expect(core.answers).toEqual([false]));
    await chosen("Don't send");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
