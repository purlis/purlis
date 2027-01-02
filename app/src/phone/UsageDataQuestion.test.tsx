// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The iPhone's own question about Usage data (#10713): whom it asks for, what can be read before
 *  answering, and what each answer leaves. Its look, keyboard and axe are its stories'. */
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { standing } from "../usageData.testkit";
import { usePhoneUsageData } from "./usageData";
import { aPhone, PHONE_SAMPLE, type StoodIn } from "./usageData.testkit";
import { UsageDataQuestion } from "./UsageDataQuestion";

afterEach(cleanup);

const QUESTION = "May this iPhone send usage data?";

function Asked({ phone }: { phone: StoodIn }) {
  return <UsageDataQuestion usage={usePhoneUsageData(phone)} />;
}

function asked(phone = aPhone()) {
  render(<Asked phone={phone} />);
  return { phone, user: userEvent.setup() };
}

const card = () => screen.findByRole("region", { name: QUESTION });
const button = (name: string) => screen.getByRole("button", { name });

describe("the iPhone's question about Usage data", () => {
  it("asks for this iPhone alone, in the words the computer asks in", async () => {
    asked();
    const question = await card();
    expect(question).toHaveTextContent(
      "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions. It goes to PostHog in the EU, for EasyDMARC, Inc., under a random ID for this device.",
    );
    expect(question).toHaveTextContent("This answer is for this iPhone alone.");
  });

  it("keeps a yes, and says so once the card has gone", async () => {
    const { phone, user } = asked();
    await card();
    await user.click(button("Send"));
    await waitFor(() => expect(screen.queryByRole("region", { name: QUESTION })).toBeNull());
    expect(phone.answers).toEqual([true]);
    const said = screen.getByRole("status");
    expect(said).toHaveTextContent("Usage data is on for this iPhone.");
    await waitFor(() => expect(said).toHaveFocus());
  });

  it("keeps a no, and does not ask again", async () => {
    const { phone, user } = asked();
    await card();
    await user.click(button("Don't send"));
    await waitFor(() => expect(screen.queryByRole("region", { name: QUESTION })).toBeNull());
    expect(phone.answers).toEqual([false]);
    expect(screen.getByRole("status")).toHaveTextContent("Usage data is off for this iPhone.");
    cleanup();
    asked(phone);
    await act(async () => {});
    expect(screen.queryByRole("region", { name: QUESTION })).toBeNull();
  });

  it("shows a sample's exact bytes and the privacy notice before an answer", async () => {
    const { phone, user } = asked();
    await card();
    await user.click(button("See exactly what's sent…"));
    const sample = await screen.findByRole("dialog", { name: "What usage data sends" });
    expect(within(sample).getByText(PHONE_SAMPLE)).toBeInTheDocument();
    await user.click(within(sample).getByRole("button", { name: "Close" }));
    await user.click(button("Read the privacy notice…"));
    const notice = await screen.findByRole("dialog", { name: "Privacy notice" });
    expect(within(notice).getByText(/EasyDMARC, Inc/, { selector: "p" })).toBeInTheDocument();
    expect(phone.answers).toEqual([]);
  });

  it("says why an answer was not kept, and still asks", async () => {
    const phone = aPhone();
    phone.fails = "purlis could not keep your answer on this iPhone: the disk is full";
    const { user } = asked(phone);
    await card();
    await user.click(button("Send"));
    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent(
        "the disk is full. Nothing is sent until you choose again.",
      ),
    );
    expect(await card()).toBeInTheDocument();
  });

  it.each([
    ["a build with nobody to send to", standing("no_recipient")],
    ["a yes that stands", standing("yes")],
    ["a no", standing("said_no")],
  ])("does not ask: %s", async (_, held) => {
    asked(aPhone(held));
    await act(async () => {});
    expect(screen.queryByRole("region", { name: QUESTION })).toBeNull();
  });

  it("asks again when what a yes was to has changed", async () => {
    asked(aPhone(standing("other_terms")));
    expect(await card()).toBeInTheDocument();
  });
});
