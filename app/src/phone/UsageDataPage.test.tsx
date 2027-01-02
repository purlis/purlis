// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The iPhone's own Usage data, seen, stopped and deleted on the phone (#10714). Its look, keyboard
 *  and axe are its stories'. */
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { standing } from "../usageData.testkit";
import { DELETION_ADDRESS } from "../usageDataWords";
import { when } from "../when";
import { Phone } from "./Phone";
import { sampleHome, sampleUnlock, SHOWN } from "./sample";
import { PhoneSettings } from "./Settings";
import { usePhoneUsageData } from "./usageData";
import {
  aPhone,
  ID,
  OLD_ID,
  ON,
  PHONE_SENT,
  PHONE_WAITING,
  type StoodIn,
} from "./usageData.testkit";
import { DeletedIdsOffer, stateSaid, UsageDataPage } from "./UsageDataPage";

afterEach(cleanup);

function Page({ phone }: { phone: StoodIn }) {
  const usage = usePhoneUsageData(phone);
  return (
    <>
      <UsageDataPage usage={usage} back={{ to: "Settings", go: () => undefined }} />
      <DeletedIdsOffer usage={usage} />
    </>
  );
}

async function page(phone = aPhone(ON)) {
  render(<Page phone={phone} />);
  await screen.findByRole("heading", { level: 2, name: "Usage data" });
  await act(async () => {});
  return { phone, user: userEvent.setup() };
}

const button = (name: string) => screen.getByRole("button", { name });
const radio = (name: string) => screen.getByRole("radio", { name });

describe("what Settings says of it", () => {
  const says = (held: typeof ON) =>
    stateSaid({
      standing: held,
      deleted: [],
      answer: () => Promise.resolve(true),
      reread: () => undefined,
      forgetDeleted: () => undefined,
    });

  it.each([
    ["On", standing("yes")],
    [`On · last sent ${when(ON.sent[0].at)}`, ON],
    ["Off", standing("said_no")],
    ["Not answered, so nothing is sent", standing("not_answered")],
    ["Off · this build sends none", standing("no_recipient")],
  ])("%s", (said, held) => expect(says(held)).toBe(said));
});

/** The whole app over a phone that holds `phone`, with its computer reached or not. */
function App({ phone, reached }: { phone: StoodIn; reached: boolean }) {
  const usage = usePhoneUsageData(phone);
  return (
    <Phone
      shown={{ ...SHOWN, reached }}
      home={sampleHome()}
      unlock={sampleUnlock}
      settleMs={0}
      usage={usage}
      settings={(toUsageData) => (
        <PhoneSettings
          computers={[]}
          onRemove={() => undefined}
          onAdd={() => undefined}
          look="phone"
          onLook={() => undefined}
          usage={usage}
          onUsageData={toUsageData}
        />
      )}
    />
  );
}

describe("from Settings", () => {
  it.each([true, false])(
    "opens from its row, and Back returns (computer reached: %s)",
    async (reached) => {
      render(<App phone={aPhone(ON)} reached={reached} />);
      const user = userEvent.setup();
      await user.click(button("Your computer and settings"));
      await user.click(await screen.findByRole("row", { name: /^Usage data, On/ }));
      await screen.findByRole("heading", { level: 2, name: "Usage data" });
      await user.click(button("Back to Settings"));
      await screen.findByRole("heading", { level: 2, name: "Settings" });
    },
  );

  it("asks in the Inbox with the computer out of reach, and keeps the answer", async () => {
    const phone = aPhone();
    render(<App phone={phone} reached={false} />);
    await screen.findByRole("region", { name: "May this iPhone send usage data?" });
    await userEvent.setup().click(button("Send"));
    await waitFor(() => expect(phone.answers).toEqual([true]));
  });
});

describe("the iPhone's Usage data page", () => {
  it("reads what the phone holds as it opens, and not over and over", async () => {
    const phone = aPhone(ON);
    const read = vi.spyOn(phone, "standing");
    await page(phone);
    await act(() => new Promise((done) => setTimeout(done, 100)));
    expect(read.mock.calls.length).toBeLessThanOrEqual(2);
  });

  it("shows what is waiting as its exact bytes", async () => {
    const { user } = await page();
    await user.click(screen.getByRole("row", { name: /^Next send/ }));
    await screen.findByRole("heading", { level: 2, name: "Waiting to be sent" });
    expect(screen.getByText(PHONE_WAITING)).toBeInTheDocument();
  });

  it("shows each send with its day, its recipient and its exact bytes", async () => {
    const { user } = await page();
    const row = screen.getByRole("row", { name: new RegExp("PostHog in the EU") });
    await user.click(row);
    await screen.findByRole("heading", { level: 2, name: when(ON.sent[0].at) });
    expect(screen.getByText(PHONE_SENT)).toBeInTheDocument();
    expect(screen.getByText(/PostHog in the EU/)).toBeInTheDocument();
  });

  it("stops and deletes at one press, then offers the deleted IDs once", async () => {
    const { phone, user } = await page();
    await user.click(radio("Don't send"));
    const offer = await screen.findByRole("dialog", { name: "Usage data is off" });
    expect(phone.answers).toEqual([false]);
    expect(offer).toHaveTextContent(OLD_ID);
    expect(offer).toHaveTextContent(ID);
    expect(offer).toHaveTextContent(
      "purlis offers these IDs once, until you close this or the app, whichever comes first",
    );
    expect(within(offer).getByText(DELETION_ADDRESS)).toBeInTheDocument();
    await user.click(within(offer).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByText("Nothing is waiting to be sent.")).toBeInTheDocument();
    expect(screen.getByText("Don't send keeps no list of what was sent.")).toBeInTheDocument();
    expect(button("Delete my data…")).toBeDisabled();
    expect(document.body).not.toHaveTextContent(ID);
  });

  it("gives this iPhone's ID to copy and where to write, and changes nothing", async () => {
    const { phone, user } = await page();
    const copied = vi.spyOn(navigator.clipboard, "writeText");
    await user.click(button("Delete my data…"));
    const sheet = await screen.findByRole("dialog", { name: "Delete my data" });
    expect(within(sheet).getByText(DELETION_ADDRESS)).toBeInTheDocument();
    await user.click(within(sheet).getAllByRole("button", { name: /^Copy/ })[0]);
    await waitFor(() => expect(copied).toHaveBeenCalledWith(`${OLD_ID}\n${ID}`));
    expect(phone.answers).toEqual([]);
  });

  it("is turned on again from the same page", async () => {
    const { phone, user } = await page(aPhone(standing("said_no")));
    await user.click(radio("Send"));
    await waitFor(() => expect(phone.answers).toEqual([true]));
    await waitFor(() => expect(radio("Send")).toBeChecked());
  });

  it("takes no yes in a build with nobody to send to, and says why", async () => {
    await page(aPhone(standing("no_recipient")));
    expect(
      screen.getByRole("region", { name: "This build cannot send usage data" }),
    ).toBeInTheDocument();
    expect(radio("Send")).toBeDisabled();
    expect(radio("Don't send")).toBeEnabled();
    expect(screen.queryByRole("button", { name: "See exactly what's sent…" })).toBeNull();
  });

  it("says why it could not be read, and claims nothing was sent", async () => {
    const phone = aPhone(ON);
    phone.unread = "purlis could not read usage data on this iPhone";
    await page(phone);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(phone.unread ?? ""));
    expect(screen.getAllByText("Usage data could not be read.")).toHaveLength(2);
    expect(screen.queryByText("This iPhone lists no sends.")).toBeNull();
  });
});
