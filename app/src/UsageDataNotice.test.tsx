// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { UNANSWERED } from "./reportAnswers";
import { ID, OLD_ID, standIn, standing, USAGE_SAMPLE, type Core } from "./usageData.testkit";
import { answerUsageData, useUsageData } from "./usageDataAnswers";
import { UsageDataNotice } from "./UsageDataNotice";

/**
 * **Someone who already answered about reports is asked about Usage data by one Notice** (#10707):
 * once for the same terms. The core is stood in at its command boundary, under a test recipient.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

/** What someone who said yes to both kinds of report kept. */
const ANSWERED = { ...UNANSWERED, crash_reports: true, agent_drafts: true, asked: true };

const settle = () =>
  act(async () => {
    await new Promise((settled) => setTimeout(settled, 0));
  });

/** A launch over what `held` keeps, once both answers have been read and drawn. */
async function launch(held: Partial<Core> = {}): Promise<Core> {
  cleanup();
  const core = standIn({ reports: ANSWERED, ...held });
  render(<UsageDataNotice />);
  await settle();
  return core;
}

const notice = () => screen.queryByRole("status", { name: /usage data/i });
const open = async () => {
  await userEvent.click(screen.getByRole("button", { name: "Choose…" }));
  return screen.findByRole("dialog", { name: "Choose whether purlis may send usage data" });
};

describe("the Notice about Usage data", () => {
  it("stands for someone who answered about reports, whose answers are no yes to it", async () => {
    const core = await launch();

    expect(notice()).toHaveTextContent("Nothing is sent now");
    expect(core.answers).toEqual([]);
    expect(core.reports).toEqual(ANSWERED);
  });

  it("opens the same choice with nothing chosen, and keeps a yes", async () => {
    const core = await launch();
    const asked = await open();

    const group = within(asked).getByRole("radiogroup", { name: "Usage data" });
    for (const radio of within(group).getAllByRole("radio")) expect(radio).not.toBeChecked();
    const save = within(asked).getByRole("button", { name: "Save" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(within(group).getByRole("radio", { name: "Send" }));
    await userEvent.click(save);

    await waitFor(() => expect(core.answers).toEqual([true]));
    expect(core.reports).toEqual(ANSWERED);
    expect(notice()).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await launch(core);
    expect(notice()).not.toBeInTheDocument();
  });

  it("shows Usage data's sample alone, and the privacy notice", async () => {
    await launch();
    const asked = await open();

    await userEvent.click(within(asked).getByRole("button", { name: "See exactly what's sent…" }));
    const sample = await screen.findByRole("dialog", { name: "What usage data sends" });
    expect([...sample.querySelectorAll("pre code")].map((one) => one.textContent)).toEqual([
      USAGE_SAMPLE,
    ]);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Read the privacy notice…" }));
    await screen.findByRole("dialog", { name: "Privacy notice" });
  });

  for (const how of ["Dismiss", "Not now", "Esc"])
    it(`means no on ${how}, and never comes back for the same terms`, async () => {
      const core = await launch();

      if (how === "Dismiss") {
        const dismiss = screen.getByRole("button", { name: "Dismiss" });
        await userEvent.hover(dismiss);
        expect(await screen.findByRole("tooltip")).toHaveTextContent("counts as Don't send");
        await userEvent.click(dismiss);
      } else {
        const asked = await open();
        if (how === "Esc") await userEvent.keyboard("{Escape}");
        else await userEvent.click(within(asked).getByRole("button", { name: "Not now" }));
      }

      await waitFor(() => expect(core.answers).toEqual([false]));
      expect(core.reports).toEqual(ANSWERED);
      expect(notice()).not.toBeInTheDocument();
      await launch(core);
      expect(notice()).not.toBeInTheDocument();
    });

  it("asks again after a yes to another company, recipient or notice, and says nothing is sent", async () => {
    await launch({ usage: standing("other_terms") });

    expect(notice()).toHaveTextContent("has changed since you said yes");
    expect(notice()).toHaveTextContent("Nothing is sent until you choose again");
  });

  it("stands again with why, when the answer could not be kept", async () => {
    const core = await launch({ fails: "purlis could not keep your answer: the disk is full." });
    const asked = await open();
    await userEvent.click(within(asked).getByRole("radio", { name: "Send" }));
    await userEvent.click(within(asked).getByRole("button", { name: "Save" }));

    await waitFor(() => expect(notice()).toHaveTextContent("the disk is full. Nothing"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(core.answers).toEqual([]);
  });

  describe("where a no could not be kept and the yes still stands", () => {
    /** A no given in Settings, over a yes that sends, which the core could not keep. */
    async function noNotKept(usage = standing("yes")) {
      const core = await launch({ usage, fails: "the disk is full" });
      expect(notice()).not.toBeInTheDocument();
      await act(() => answerUsageData(false));
      return core;
    }

    it("says that sending goes on, never that it stopped", async () => {
      await noNotKept();

      expect(notice()).toHaveTextContent(
        "the disk is full. Usage data is still on, and purlis goes on sending it until a Don't send is kept.",
      );
      expect(notice()).not.toHaveTextContent("Nothing is sent");
    });

    it("stands through a later reading, until the no is kept", async () => {
      const core = await noNotKept();
      fireEvent.focus(window);
      await settle();
      expect(notice()).toBeInTheDocument();

      core.fails = undefined;
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

      await waitFor(() => expect(core.answers).toEqual([false]));
      expect(await screen.findByRole("status")).toHaveAccessibleName("Usage data is off");
    });

    it("goes once the yes it was about is no longer the one that stands", async () => {
      const core = await noNotKept();
      core.usage = standing("yes", false, { id: "a newer one" });

      fireEvent.focus(window);

      await waitFor(() => expect(notice()).not.toBeInTheDocument());
      expect(core.answers).toEqual([]);
    });

    it("asks nothing while DO_NOT_TRACK is set, since nothing is sent", async () => {
      await noNotKept(standing("do_not_track"));
      expect(notice()).not.toBeInTheDocument();
    });
  });

  it("goes once another window was answered, so its Dismiss never undoes that yes", async () => {
    const core = await launch();
    core.usage = standing("yes");

    fireEvent.focus(window);

    await waitFor(() => expect(notice()).not.toBeInTheDocument());
    expect(core.answers).toEqual([]);
  });

  it("stands where a later reading fails", async () => {
    await launch();
    mockIPC((cmd) => {
      if (cmd === "usage_data") throw new Error("not read");
      return null;
    });

    fireEvent.focus(window);
    await settle();

    expect(notice()).toBeInTheDocument();
  });

  for (const [said, answer] of [
    ["yes", "Send"],
    ["no", "Don't send"],
  ] as const)
    it(`is not asked again after a kept ${said} that cannot be read back`, async () => {
      const core = await launch({ usage: standing("other_terms"), unreadAfter: "it is locked" });
      const asked = await open();
      await userEvent.click(within(asked).getByRole("radio", { name: answer }));
      await userEvent.click(within(asked).getByRole("button", { name: "Save" }));

      await waitFor(() => expect(core.answers).toEqual([said === "yes"]));
      await settle();
      expect(screen.queryByRole("button", { name: "Choose…" })).not.toBeInTheDocument();
      const off = screen.queryByRole("status", { name: "Usage data is off" });
      if (said === "yes") expect(off).not.toBeInTheDocument();
      else expect(off).toBeInTheDocument();
    });

  describe("after a no to a device that had said yes", () => {
    const off = () => screen.queryByRole("status", { name: "Usage data is off" });
    /** The IDs Settings is to offer, oldest first, as the shared store holds them. */
    function Held() {
      return <output>{useUsageData().deleted.join(" ")}</output>;
    }
    const held = () => document.querySelector("output")?.textContent;

    it("keeps the deleted IDs and says Settings can delete what was sent", async () => {
      const told = await launch({ usage: standing("other_terms") });
      render(<Held />);
      // What this window read may be older than what the no deletes: the core's word is kept.
      told.usage = { ...told.usage, id: ID, previous_ids: [OLD_ID, "newer"] };
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

      await waitFor(() =>
        expect(off()).toHaveTextContent(/Settings › You › Usage data can .* deleted/),
      );
      expect(held()).toBe(`${OLD_ID} newer ${ID}`);

      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
      expect(off()).not.toBeInTheDocument();
      // Only the Notice goes: Settings can still offer them.
      expect(held()).toBe(`${OLD_ID} newer ${ID}`);
      expect(told.answers).toEqual([false]);
    });

    const LEFT = "purlis could not delete the list of what this machine sent: it is locked.";

    it("says that the sent list is still here, and still offers the IDs", async () => {
      await launch({ usage: standing("other_terms"), sentListLeft: LEFT });
      render(<Held />);
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

      await waitFor(() => expect(off()).toHaveTextContent(LEFT));
      expect(off()).toHaveTextContent("Settings › You › Usage data");
      expect(held()).toBe(`${OLD_ID} ${ID}`);
    });

    it("says that the sent list is still here where no ID was", async () => {
      await launch({ sentListLeft: LEFT });
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

      await waitFor(() => expect(off()).toHaveTextContent(LEFT));
      expect(off()).not.toHaveTextContent("Settings › You › Usage data");
    });

    it("offers nothing where the no was not kept, since nothing was deleted", async () => {
      await launch({ usage: standing("other_terms"), fails: "the disk is full" });
      render(<Held />);
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

      await waitFor(() => expect(notice()).toHaveTextContent("the disk is full. Nothing"));
      expect(off()).not.toBeInTheDocument();
      expect(held()).toBe("");
    });

    it("goes once Usage data is on again, and Settings can still offer the IDs", async () => {
      await launch({ usage: standing("other_terms") });
      render(<Held />);
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
      await waitFor(() => expect(off()).toBeInTheDocument());

      await act(() => answerUsageData(true));

      expect(off()).not.toBeInTheDocument();
      expect(held()).toBe(`${OLD_ID} ${ID}`);
    });

    it("says nothing of it to someone who never said yes", async () => {
      const core = await launch();
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));

      await waitFor(() => expect(core.answers).toEqual([false]));
      await settle();
      expect(screen.queryByRole("status")).not.toBeInTheDocument();
    });

    it("keeps them nowhere past this launch", async () => {
      const core = await launch({ usage: standing("other_terms") });
      await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
      await waitFor(() => expect(off()).toBeInTheDocument());

      await launch(core);
      render(<Held />);
      expect(off()).not.toBeInTheDocument();
      expect(held()).toBe("");
      const stored = JSON.stringify({ ...localStorage, ...sessionStorage });
      expect(stored).not.toContain(ID);
    });
  });

  for (const [why, held] of [
    ["in a build with no recipient", { usage: standing("no_recipient") }],
    ["while DO_NOT_TRACK is set", { usage: standing("not_answered", true) }],
    ["after a no", { usage: standing("said_no") }],
    ["after a yes that stands", { usage: standing("yes") }],
    ["to someone new, whom the question asks", { reports: UNANSWERED }],
  ] as const)
    it(`is not shown ${why}`, async () => {
      await launch(held);
      expect(notice()).not.toBeInTheDocument();
    });
});
