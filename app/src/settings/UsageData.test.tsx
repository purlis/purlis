// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { LiveRow, ShownWhile } from "./SettingsTab";
import { notYet, type LiveSetting } from "./groups";
import { reportsGroup } from "./reports";
import { usageDataGroup } from "./usageData";
import {
  ID,
  OLD_ID,
  SENT,
  standIn,
  standing,
  USAGE_SAMPLE,
  WAITING,
  type Core,
} from "../usageData.testkit";
import { answerUsageData } from "../usageDataAnswers";

/**
 * **You › Usage data** (#10708, spec #10702): the answer, what waits, every send and Delete my
 * data, over a core with a test recipient, since no build has a real one yet.
 */
afterEach(() => {
  cleanup();
  clearMocks();
});

function DrawnGroup() {
  return usageDataGroup().settings.map((one) => (
    <ShownWhile key={one.id} useShown={(one as LiveSetting).useShown}>
      <LiveRow setting={one as LiveSetting} />
    </ShownWhile>
  ));
}

function open(core: Partial<Core>): Core {
  const stood = standIn(core);
  render(<DrawnGroup />);
  return stood;
}

const settle = () =>
  act(async () => {
    await new Promise((done) => setTimeout(done, 0));
  });
const radio = (name: string) => screen.getByRole("radio", { name });
const chosen = (name: string) => waitFor(() => expect(radio(name)).toBeChecked());
const settled = () => waitFor(() => expect(screen.queryByText("Reading usage data…")).toBeNull());
const bytesIn = (dialog: HTMLElement, label: string) =>
  within(dialog).getByRole("figure", { name: label }).querySelector("code")?.textContent;

describe("the answer about usage data in Settings", () => {
  it("says what is sent, to whom and for which company, in the ticket's words", async () => {
    open({ usage: standing("not_answered") });
    await settled();
    expect(
      screen.getByText(
        "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions. It goes to PostHog in the EU, for EasyDMARC, Inc., under a random ID for this device.",
      ),
    ).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/anonymous/i);
  });

  it("chooses nothing for someone who has not answered, and keeps a yes", async () => {
    const core = open({ usage: standing("not_answered") });
    await settled();
    expect(radio("Send")).not.toBeChecked();
    expect(radio("Don't send")).not.toBeChecked();

    await userEvent.click(radio("Send"));

    await chosen("Send");
    expect(core.answers).toEqual([true]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("asks again after a yes to other terms, with nothing chosen", async () => {
    open({ usage: standing("other_terms") });
    expect(await screen.findByText(/has changed since you said yes/)).toBeInTheDocument();
    expect(radio("Send")).not.toBeChecked();
    expect(radio("Send")).toBeEnabled();
  });

  it("shows what this machine still holds, and why, when an answer cannot be kept", async () => {
    open({ usage: standing("yes"), fails: "The disk is full." });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    expect(
      await screen.findByText(
        "The disk is full. Usage data is still on, and purlis goes on sending it until a Don't send is kept.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Nothing is sent until/)).not.toBeInTheDocument();
    await chosen("Send");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  for (const [sends, says] of [
    ["said_no", "Nothing is sent until you choose again."],
    ["not_answered", "Nothing is sent until you choose again."],
  ] as const)
    it(`says nothing is sent when a yes cannot be kept over ${sends}`, async () => {
      open({ usage: standing(sends), fails: "The disk is full." });
      await settled();
      await userEvent.click(radio("Send"));
      expect(await screen.findByText(`The disk is full. ${says}`)).toBeInTheDocument();
      expect(radio("Send")).not.toBeChecked();
    });

  for (const sends of ["do_not_track", "no_recipient"] as const)
    it(`says that the yes still stands when a no cannot be kept under ${sends}`, async () => {
      const yes = { answer: standing("yes").answer };
      open({ usage: standing(sends, true, yes), fails: "The disk is full." });
      await chosen("Send");
      await userEvent.click(radio("Don't send"));
      expect(
        await screen.findByText(
          "The disk is full. Nothing is sent now, but your earlier yes still stands.",
        ),
      ).toBeInTheDocument();
    });

  it("claims nothing of what is sent when a no cannot be kept over what was never read", async () => {
    const core = open({
      usage: standing("yes"),
      unread: "It is locked.",
      fails: "The disk is full.",
    });
    await screen.findAllByText(/It is locked/);
    await userEvent.click(radio("Don't send"));
    expect(await screen.findByText("The disk is full.")).toBeInTheDocument();
    expect(screen.queryByText(/Nothing is sent/)).not.toBeInTheDocument();

    core.unread = undefined;
    fireEvent.focus(window);

    expect(await screen.findByText(/The disk is full\. Usage data is still on/)).toBeVisible();
  });

  it("names whom this build sends to, not a company of its own", async () => {
    const terms = { company: "Example Company", recipient: "a recording", notice: 2 };
    const question = { asks: true, terms, sample: USAGE_SAMPLE };
    open({ usage: standing("not_answered", false, { question }) });
    expect(await screen.findByText(/goes to a recording, for Example Company/)).toBeInTheDocument();
    expect(screen.getByText(/a recording, which sees your IP address/)).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/PostHog|EasyDMARC/);
  });

  it("reads again as the window comes to the front, since a send may have left", async () => {
    const core = open({ usage: standing("yes", false, { waiting: WAITING }) });
    await screen.findByRole("grid", { name: "Waiting to be sent" });
    core.usage = standing("yes", false, { sent: SENT });
    fireEvent.focus(window);
    expect(await screen.findByText("Nothing is waiting to be sent.")).toBeInTheDocument();
    expect(screen.getByRole("grid", { name: "Sent from this computer" })).toBeInTheDocument();
  });

  it("reads again each time Settings is opened", async () => {
    const core = open({ usage: standing("not_answered") });
    await settled();
    cleanup();
    core.usage = standing("yes");
    render(<DrawnGroup />);
    await chosen("Send");
  });

  it("claims nothing about what was sent when it could not be read", async () => {
    open({ unread: "The file is not readable." });
    expect(await screen.findAllByText(/The file is not readable\./)).not.toHaveLength(0);
    expect(screen.queryByText("Nothing is waiting to be sent.")).not.toBeInTheDocument();
    expect(screen.queryByText(/lists no sends/)).not.toBeInTheDocument();
  });
});

describe("why nothing is sent", () => {
  it("says a build with no recipient cannot send, and takes no yes", async () => {
    open({ usage: standing("no_recipient") });
    expect(await screen.findByText("This build cannot send usage data")).toBeInTheDocument();
    expect(radio("Send")).toBeDisabled();
  });

  it("names DO_NOT_TRACK over a yes, which can still be taken back", async () => {
    const core = open({ usage: standing("do_not_track") });
    expect(await screen.findByText("Usage data is off")).toBeInTheDocument();
    expect(screen.getAllByText(/DO_NOT_TRACK is set where purlis was started/)[0]).toBeVisible();
    await chosen("Send");

    await userEvent.click(radio("Don't send"));

    await waitFor(() => expect(core.answers).toEqual([false]));
  });

  it("names DO_NOT_TRACK before any answer, and takes no yes under it", async () => {
    open({ usage: standing("not_answered", true) });
    expect(await screen.findByText("Usage data is off")).toBeInTheDocument();
    expect(screen.getAllByText(/DO_NOT_TRACK is set where purlis was started/)[0]).toBeVisible();
    expect(radio("Send")).toBeDisabled();
    expect(radio("Don't send")).toBeEnabled();
  });

  it("names DO_NOT_TRACK after a no, and takes no yes under it (#11057)", async () => {
    open({ usage: standing("said_no", true) });
    await chosen("Don't send");
    expect(screen.getByText("Usage data is off")).toBeInTheDocument();
    expect(screen.getAllByText(/DO_NOT_TRACK is set where purlis was started/)[0]).toBeVisible();
    expect(radio("Send")).toBeDisabled();
    expect(radio("Don't send")).toBeEnabled();
  });

  it("still names DO_NOT_TRACK once a yes under it was taken back", async () => {
    open({ usage: standing("do_not_track") });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    // The IDs a no deletes are shown over Settings until they are closed.
    const ids = await screen.findByRole("dialog", { name: "Usage data is off" });
    await userEvent.click(within(ids).getByRole("button", { name: "Close" }));
    await chosen("Don't send");
    expect(screen.getByText("Usage data is off")).toBeInTheDocument();
    expect(radio("Send")).toBeDisabled();
  });

  it("takes no yes to terms it cannot show", async () => {
    open({ usage: standing("not_answered", false, { question: null }) });
    expect(await screen.findByText("Usage data cannot be turned on now")).toBeInTheDocument();
    expect(radio("Send")).toBeDisabled();
  });

  it("gives no reason while it sends, or after a no", async () => {
    for (const sends of ["yes", "said_no"] as const) {
      open({ usage: standing(sends) });
      await settled();
      expect(screen.queryByText(/DO_NOT_TRACK|cannot send|has changed/)).not.toBeInTheDocument();
      cleanup();
    }
  });
});

describe("what waits and what was sent", () => {
  it("opens the exact bytes that wait", async () => {
    open({ usage: standing("yes", false, { waiting: WAITING }) });
    const list = await screen.findByRole("grid", { name: "Waiting to be sent" });
    await userEvent.click(within(list).getByRole("row"));
    const dialog = await screen.findByRole("dialog", { name: "Waiting to be sent" });
    expect(bytesIn(dialog, "Its exact bytes")).toBe(WAITING);
  });

  it("lists every send, newest first, and opens the exact bytes that left", async () => {
    open({ usage: standing("yes", false, { sent: SENT }) });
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
    open({ usage: standing("yes") });
    expect(await screen.findByText("Nothing is waiting to be sent.")).toBeInTheDocument();
    expect(screen.getByText("This computer lists no sends.")).toBeInTheDocument();
  });

  it("shows a sample's exact bytes before any answer", async () => {
    open({ usage: standing("not_answered") });
    await userEvent.click(await screen.findByRole("button", { name: "See exactly what's sent…" }));
    const dialog = await screen.findByRole("dialog", { name: "What usage data sends" });
    expect(bytesIn(dialog, "Usage data, with made-up values")).toBe(USAGE_SAMPLE);
  });
});

describe("having what was sent deleted", () => {
  const button = () => screen.getByRole("button", { name: "Delete my data…" });

  it("gives every ID, a way to copy them and where to write, and turns nothing off", async () => {
    const user = userEvent.setup();
    const core = open({ usage: standing("yes", false, { sent: SENT }) });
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
    open({ usage: standing("said_no") });
    await settled();
    expect(button()).toBeDisabled();
  });

  it("turns off at one press, then offers the deleted IDs until the offer is closed", async () => {
    const core = open({
      usage: standing("yes", false, { waiting: WAITING, sent: SENT }),
    });
    await chosen("Send");

    await userEvent.click(radio("Don't send"));

    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(core.answers).toEqual([false]);
    expect(bytesIn(offer, "Your IDs")).toBe(`${OLD_ID}\n${ID}`);
    expect(offer).toHaveTextContent(
      "purlis offers these IDs once, until you close this or the window, whichever comes first",
    );

    await userEvent.click(within(offer).getByRole("button", { name: "Close" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Nothing is waiting to be sent.")).toBeInTheDocument();
    // What was sent did leave: only the list of it is gone.
    expect(screen.queryByText(/lists no sends/)).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(ID);
    expect(button()).toBeDisabled();
    // Held in memory alone: the window's own stores never had them.
    expect(JSON.stringify({ ...localStorage, ...sessionStorage })).not.toContain(ID);
  });

  it("keeps the offer for the next time Settings is drawn, where it was not closed", async () => {
    open({ usage: standing("yes") });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    await screen.findByRole("dialog", { name: "Usage data is off" });
    cleanup();
    render(<LiveRow setting={usageDataGroup().settings[0] as LiveSetting} />);
    expect(await screen.findByRole("dialog", { name: "Usage data is off" })).toBeInTheDocument();
  });

  it("says that the sent list is still here where a no left it, and still offers the IDs", async () => {
    const LEFT = "purlis could not delete the list of what this machine sent: it is locked.";
    open({ usage: standing("yes", false, { sent: SENT }), sentListLeft: LEFT });
    await chosen("Send");
    await userEvent.click(radio("Don't send"));
    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(bytesIn(offer, "Your IDs")).toBe(`${OLD_ID}\n${ID}`);
    await userEvent.click(within(offer).getByRole("button", { name: "Close" }));

    expect(screen.getAllByText(LEFT)).not.toHaveLength(0);
    expect(screen.queryByText(/keeps no list/)).not.toBeInTheDocument();
  });

  it("offers what a no in the Notice deleted, when Settings is opened after it", async () => {
    standIn({ usage: standing("other_terms") });
    await answerUsageData(false);
    render(<LiveRow setting={usageDataGroup().settings[0] as LiveSetting} />);
    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(bytesIn(offer, "Your IDs")).toBe(`${OLD_ID}\n${ID}`);
  });

  it("never says it is off over a yes given since, and Delete my data still has those IDs", async () => {
    standIn({ usage: standing("other_terms", false, { id: "before", previous_ids: [] }) });
    await answerUsageData(false);
    await answerUsageData(true);
    render(<DrawnGroup />);
    await chosen("Send");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await userEvent.click(button());
    const dialog = await screen.findByRole("dialog", { name: "Delete my data" });
    expect(bytesIn(dialog, "Your IDs")).toBe(`before\n${ID}`);
  });

  it("takes no Send while a no is being kept, so its offer never speaks over a yes", async () => {
    const core = open({ usage: standing("yes") });
    await chosen("Send");
    void answerUsageData(false);
    await answerUsageData(true);
    await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(core.answers).toEqual([false]);
  });

  it("takes a no given while a yes is being kept", async () => {
    const core = open({ usage: standing("not_answered") });
    await settled();
    void answerUsageData(true);
    await answerUsageData(false);
    expect(core.answers).toEqual([true, false]);
    // The yes made an ID, so the no has one to offer.
    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(bytesIn(offer, "Your ID")).toBe(ID);
  });

  it("offers nothing after a no from someone who never had an ID", async () => {
    const core = open({ usage: standing("not_answered") });
    await settled();
    await userEvent.click(radio("Don't send"));
    await waitFor(() => expect(core.answers).toEqual([false]));
    await chosen("Don't send");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("the privacy notice", () => {
  const READ = { name: "Read the privacy notice…" };
  /** Where the palette and the search list it: they ask without drawing it. */
  const listed = () =>
    [reportsGroup(), usageDataGroup()].flatMap((group) =>
      group.settings
        .filter((one) => one.label === "Privacy notice" && !notYet(one))
        .map(() => group.label),
    );

  it("opens from this group alone, whatever was answered", async () => {
    open({ usage: standing("said_no") });
    await settled();
    expect(listed()).toEqual(["Usage data"]);

    await userEvent.click(screen.getByRole("button", READ));

    const dialog = await screen.findByRole("dialog", { name: "Privacy notice" });
    expect(within(dialog).getByText(/This is a draft/)).toBeInTheDocument();
  });

  it("is still there where no sample could be made", async () => {
    open({ usage: standing("yes", false, { question: null }) });
    expect(await screen.findByRole("button", READ)).toBeInTheDocument();
  });

  it("is not there in a build with no recipient, since its text is a draft", async () => {
    open({ usage: standing("no_recipient") });
    await settled();
    await settle();
    expect(listed()).toEqual([]);
    expect(screen.queryByRole("button", READ)).not.toBeInTheDocument();
  });
});
