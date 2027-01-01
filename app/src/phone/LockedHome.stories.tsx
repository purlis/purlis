// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A locked home on a phone** (part of #10610), drawn against a fake home at an iPhone's width and
 * text: one this phone may unlock, one it cannot, which is every phone's until phone presets are
 * built, the unlock under way, refused and not answered, and the Inbox with the asks that waited.
 *
 * What a phone may do is given (`mayUnlock`), as its preset will say it. The fake home seals nothing
 * and asks for no Face ID: each answer is the story's.
 */
import { useEffect, useRef, useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, screen, waitFor, within } from "storybook/test";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  PHONE_BODIES,
  tabInto,
  untilAtWork,
  untilFocused,
} from "../stories.testkit";
import { LockedHome, type LockedAt, type NotUnlocked } from "./LockedHome";
import { Phone } from "./Phone";
import { INSTALL, NOW, sampleHome, sampleUnlock, withAsks } from "./sample";
import { PhoneSettings } from "./Settings";

/** What the fake home answers to an unlock: it opens, says why not, or is never heard from. */
type Answer = { is: "unlocked" } | { is: "refused"; why: NotUnlocked } | { is: "no_answer" };

const never = () => new Promise<never>(() => {});

function FakeHome({
  name,
  mayUnlock,
  faceID,
  answer,
  onCheck,
  chatAsks,
}: {
  name: string;
  /** Whether this phone's preset lets it unlock the home: given. */
  mayUnlock: boolean;
  /** What the person does at Face ID: whether it went through. */
  faceID: () => Promise<boolean>;
  /** What the home answers once it is sent the key. */
  answer: () => Promise<Answer>;
  onCheck: () => void;
  /** When the first chat that came back raises its ask. */
  chatAsks: () => Promise<void>;
}) {
  const [checked, setChecked] = useState(false);
  const [asked, setAsked] = useState(false);
  const [at, setAt] = useState<LockedAt | { is: "unlocked" }>({ is: "locked" });
  const unlocked = useRef<HTMLDivElement>(null);
  const isOpen = at.is === "unlocked";
  // The button pressed goes with its screen, so the keyboard starts at the top of the Inbox.
  useEffect(() => {
    if (isOpen) unlocked.current?.querySelector("h1")?.focus();
  }, [isOpen]);
  useEffect(() => {
    if (isOpen) void chatAsks().then(() => setAsked(true));
  }, [isOpen, chatAsks]);
  const unlock = async () => {
    setAt({ is: "asking" });
    if (!(await faceID())) return setAt({ is: "declined" });
    setAt({ is: "unlocking" });
    setAt(await answer());
  };
  if (at.is === "unlocked") {
    // An ask raised after the unlock is a new one, so its age starts then.
    const asks = asked ? [{ ...INSTALL, since: NOW, expires: NOW + 480 }] : [];
    const back = withAsks(asks);
    return (
      <div ref={unlocked} style={{ blockSize: "100%" }}>
        <Phone
          shown={{
            ...back,
            returning: true,
            snapshot: { ...back.snapshot, home_name: name, finished: [] },
          }}
          home={sampleHome()}
          unlock={sampleUnlock}
          settleMs={0}
        />
      </div>
    );
  }
  return (
    <LockedHome
      home={name}
      at={at}
      unlockName="Face ID"
      checked={checked}
      settings={
        <PhoneSettings
          computers={[{ id: "studio", name, address: "192.168.8.23", standing: { is: "locked" } }]}
          onRemove={() => {}}
          onAdd={() => {}}
          look="phone"
          onLook={() => {}}
        />
      }
      onUnlock={mayUnlock ? () => void unlock() : undefined}
      onCheck={() => {
        onCheck();
        setChecked(true);
      }}
    />
  );
}

/** Lets the story say when the first chat asks. */
let letChatAsk = () => {};
const chatAsks = () => new Promise<void>((raise) => (letChatAsk = raise));

const meta = {
  title: "phone/LockedHome",
  component: FakeHome,
  args: {
    name: "Studio server",
    mayUnlock: true,
    faceID: () => Promise.resolve(true),
    answer: () => Promise.resolve<Answer>({ is: "unlocked" }),
    onCheck: fn(),
    chatAsks,
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 393, blockSize: 852 }}>
        <Story />
      </div>
    ),
    atAPhonesTextSize(PHONE_BODIES.default),
  ],
} satisfies Meta<typeof FakeHome>;

export default meta;
type Story = StoryObj<typeof meta>;
type Keys = Parameters<NonNullable<Story["play"]>>[0]["userEvent"];

const button = (name: string) => () => screen.getByRole("button", { name });
const unlockOf = (home: string) => button(`Unlock ${home}`);
const checkOf = (home: string) => button(`Check ${home} again`);

/** Goes to a button by Tab: a finger's target, in sight. */
async function reaches(target: () => HTMLElement, step: string) {
  await tabInto(target);
  await untilFocused(target, step);
  expectFocusInSight();
  await expect(target().getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
}

/** Presses Unlock from the keyboard. */
async function unlocks(keys: Keys) {
  await reaches(unlockOf("Studio server"), "Unlock");
  await keys.keyboard("{Enter}");
}

/** The Unlock button went, and the keyboard is on the one way on that is left. */
async function onlyChecks() {
  await untilFocused(checkOf("Studio server"), "Check again, once Unlock has gone");
  expectFocusInSight();
  await expect(screen.queryByRole("button", { name: /^Unlock/ })).toBeNull();
}

const computer = button("Your computer and settings");

/** **Locked after a restart, and this phone may unlock it**: this phone's Unlock first, then Check
 *  again, and the other ways under them. Nothing the home sent before is drawn. */
export const MayUnlock: Story = {
  play: async ({ args, canvas, userEvent }) => {
    await expect(canvas.getByText("Studio server is locked")).toBeVisible();
    await expect(canvas.queryByRole("grid")).toBeNull();
    await expect(canvas.getByText(/You can also unlock it/)).toBeVisible();
    await reaches(unlockOf("Studio server"), "Unlock comes after the computer button");
    await userEvent.tab();
    await untilFocused(checkOf("Studio server"), "then Check again");
    expectFocusInSight();
    await expect(args.onCheck).not.toHaveBeenCalled();
  },
};

/** **Still locked after a Check**: it says that it has just looked. */
export const CheckedStillLocked: Story = {
  play: async ({ args, canvas, userEvent }) => {
    await reaches(checkOf("Studio server"), "Check again");
    await userEvent.keyboard("{Enter}");
    await expect(args.onCheck).toHaveBeenCalledOnce();
    await expect(await canvas.findByText("Checked just now")).toBeVisible();
    await untilFocused(checkOf("Studio server"), "the keyboard stays on Check again");
  },
};

/** **This phone cannot unlock it**: every phone's screen until phone presets are built, and later one
 *  at Read and answer, or a frozen one. It says what can, and offers no Unlock. */
export const CannotUnlock: Story = {
  args: { mayUnlock: false },
  play: async ({ args, canvas, userEvent }) => {
    await expect(canvas.getByText(/This phone cannot unlock it\./)).toBeVisible();
    await expect(canvas.getByText("purlis home unlock").tagName).toBe("CODE");
    await expect(canvas.queryByRole("textbox")).toBeNull();
    await expect(canvas.queryByRole("button", { name: /^Unlock/ })).toBeNull();
    await reaches(checkOf("Studio server"), "Check again");
    await userEvent.keyboard("{Enter}");
    await expect(args.onCheck).toHaveBeenCalledOnce();
  },
};

/** **The computers, while the home is locked**: the list is the phone's own. Back returns the
 *  keyboard to the computer button. */
export const ItsComputers: Story = {
  play: async ({ canvas, userEvent }) => {
    await reaches(computer, "the computer button");
    await userEvent.keyboard("{Enter}");
    await expect(await canvas.findByText("Locked")).toBeVisible();
    const back = button("Back to Studio server");
    await tabInto(back);
    await untilFocused(back, "Back");
    await userEvent.keyboard("{Enter}");
    await untilFocused(computer, "back where it was opened from");
    await userEvent.keyboard("{Enter}");
    await expect(await canvas.findByText("Locked")).toBeVisible();
  },
};

/** **Unlocking**: Face ID went through, and the home has not answered yet. The button keeps the
 *  keyboard and its size. Whoever wires this ends it with a timeout to *did not answer*, since
 *  Check again is off until then. */
export const Unlocking: Story = {
  args: { answer: never },
  play: async ({ canvas, userEvent }) => {
    const wide = unlockOf("Studio server")().getBoundingClientRect().width;
    await unlocks(userEvent);
    const working = button("Unlocking Studio server…");
    await untilAtWork(working);
    await untilFocused(working, "Unlock keeps the keyboard while it works");
    expectFocusInSight();
    await expect(working().getBoundingClientRect().width).toBeCloseTo(wide, 0);
    await expect(checkOf("Studio server")()).toHaveAttribute("aria-disabled", "true");
    await expect(canvas.getByText("Studio server is locked")).toBeVisible();
  },
};

/** **Face ID did not go through**: nothing was sent, and Unlock is there to press again. */
export const FaceIDDeclined: Story = {
  args: { faceID: () => Promise.resolve(false) },
  play: async ({ canvas, userEvent }) => {
    await unlocks(userEvent);
    await expect(
      await canvas.findByText("Face ID did not go through, so Studio server is still locked."),
    ).toBeVisible();
    await untilFocused(unlockOf("Studio server"), "Unlock, to try again");
    expectFocusInSight();
  },
};

/** **Refused**: the home's list says that this phone may not unlock it. */
export const NotAllowed: Story = {
  args: { answer: () => Promise.resolve({ is: "refused", why: "not_allowed" }) },
  play: async ({ canvas, userEvent }) => {
    await unlocks(userEvent);
    await expect(await canvas.findByText(/This phone may not unlock it\./)).toBeVisible();
    await onlyChecks();
  },
};

/** **The home could not be confirmed**: the headline claims nothing of it, and there is no Unlock. */
export const NotThisHome: Story = {
  args: { answer: () => Promise.resolve({ is: "refused", why: "not_this_home" }) },
  play: async ({ canvas, userEvent }) => {
    await unlocks(userEvent);
    await expect(
      await canvas.findByText("This phone cannot tell whether this is Studio server"),
    ).toBeVisible();
    await expect(canvas.queryByText("Studio server is locked")).toBeNull();
    await onlyChecks();
  },
};

/** **No answer**: the home may have unlocked, so nothing here says that it is locked. Unlock is
 *  there to try again. */
export const NoAnswer: Story = {
  args: { answer: () => Promise.resolve({ is: "no_answer" }) },
  play: async ({ canvas, userEvent }) => {
    await unlocks(userEvent);
    await expect(await canvas.findByText("Studio server did not answer")).toBeVisible();
    await expect(canvas.queryByText("Studio server is locked")).toBeNull();
    await untilFocused(unlockOf("Studio server"), "Unlock, to try again");
    expectFocusInSight();
  },
};

/** **Unlocked**: the Inbox takes the screen's place and says that the chats are coming back. No ask
 *  from before is shown as open: each is shown as its chat raises it, with its new age. The
 *  keyboard is on the title, and Tab goes on to the ask. **#10610 settles how this is built.** */
export const Unlocked: Story = {
  play: async ({ canvas, userEvent }) => {
    await unlocks(userEvent);
    // Each tab says it, and the Inbox's is the one in sight.
    await expect((await canvas.findAllByText("Your chats are coming back."))[0]).toBeVisible();
    await untilFocused(
      () => canvas.getByRole("heading", { level: 1, name: "Inbox" }),
      "the Inbox's title",
    );
    await expect(canvas.queryByRole("grid", { name: "Waiting for you" })).toBeNull();
    await expect(canvas.queryByText("Nothing waits for you")).toBeNull();
    letChatAsk();
    const waiting = await canvas.findByRole("grid", { name: "Waiting for you" });
    await expect(within(waiting).getAllByRole("row")).toHaveLength(1);
    const first = () => within(waiting).getAllByRole("row")[0];
    await tabInto(first);
    await untilFocused(first, "the ask a chat has just raised");
    expectFocusInSight();
  },
};

const LONG = "Build and release server in the Frankfurt office";

/** **A long name at an accessibility text size**: it breaks, nothing is cut, and the screen scrolls
 *  to Check again. */
export const ALongNameAtAnAccessibilityText: Story = {
  args: { name: LONG, mayUnlock: false },
  decorators: [atAPhonesTextSize(PHONE_BODIES.accessibility)],
  play: async ({ canvas }) => {
    const headline = canvas.getByText(`${LONG} is locked`);
    expectReadableAtTwiceTheText([headline, checkOf(LONG)()]);
    await expect(headline.getBoundingClientRect().top).toBeGreaterThanOrEqual(0);
    await reaches(checkOf(LONG), "Check again");
    await waitFor(() => expect(checkOf(LONG)()).toBeVisible());
  },
};
