// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A held forge act in Asks** (one login F2; ADR 0128 D8): the four kinds a chat can ask for, each
 * with every field its digest covers, the press that asks once more, and a Don't beside it. Walked
 * by the keyboard and held to axe, like every component (`docs/component-stories.md`).
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import type { HeldActShown } from "./bindings";
import { HeldActRow, onceMoreSaid, type FirstPress } from "./HeldActAsks";
import {
  CI_PUSH,
  CI_PUSH_MERGED,
  CI_PUSH_NEEDS_SIGN_IN,
  FORK,
  RELEASE,
  TAG,
} from "./HeldActAsks.fixtures";
import { expectFocusInSight } from "./stories.testkit";

/** One ask, as Asks draws it, with the two presses walked: what it said last is written beside it. */
function OneAsk({ act }: { act: HeldActShown }) {
  const [first, setFirst] = useState<FirstPress>();
  const [said, setSaid] = useState("Nothing pressed yet");
  return (
    <div style={{ inlineSize: "32rem", maxInlineSize: "100%" }}>
      <ul style={{ margin: 0, padding: 0, listStyle: "none" }}>
        <HeldActRow
          act={act}
          first={first}
          onPress={() => {
            if (first === undefined) setFirst({ nonce: "nonce-1", digest: act.digest });
            else {
              setFirst(undefined);
              setSaid("Made, with the nonce the first press returned");
            }
          }}
          onCancel={() => setFirst(undefined)}
          onDont={() => {
            setFirst(undefined);
            setSaid("Put away; nothing was made");
          }}
          onProtect={() => setSaid("Protected; the chat was told to push again")}
        />
      </ul>
      <p role="status">{said}</p>
    </div>
  );
}

const meta = {
  component: OneAsk,
  args: { act: TAG },
} satisfies Meta<typeof OneAsk>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A tag: the commit and whether it is on the default branch. Tab reaches the press, then Don't. */
export const Tag: Story = {
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByText(TAG.rows[3].value)).toBeInTheDocument();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Make the tag" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Don't" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText("Put away; nothing was made")).toBeInTheDocument());
  },
};

/** A release: the notes shown whole under its facts, then the press. */
export const Release: Story = {
  args: { act: RELEASE },
  play: async ({ canvas }) => {
    await expect(canvas.getByRole("figure", { name: "Notes" })).toHaveTextContent(
      "Fixes the crash on first launch.",
    );
    await expect(canvas.getByRole("button", { name: "Make the release" })).toBeInTheDocument();
  },
};

/** A CI-file push: the changed lines with their paths, which a person reads before pressing. */
export const CiFilePush: Story = {
  args: { act: CI_PUSH },
  play: async ({ canvas }) => {
    await expect(canvas.getByRole("figure", { name: "Changed lines" })).toHaveTextContent(
      "+++ b/.github/workflows/ci.yml",
    );
    await expect(canvas.getByRole("button", { name: "Push the branch" })).toBeInTheDocument();
  },
};

/**
 * A CI-file push that waits on the second sign-in (#8265): the row says why, Tab walks the changed
 * lines (their Copy, then the lines), reaches Allow CI files, and the push waits, so Tab goes past
 * it to Don't.
 */
export const CiFilePushWaitsOnTheSignIn: Story = {
  args: { act: CI_PUSH_NEEDS_SIGN_IN },
  play: async ({ canvas, userEvent }) => {
    await expect(
      canvas.getByText(/waits on the sign-in that allows CI files for octocat/),
    ).toBeInTheDocument();
    await expect(canvas.getByRole("button", { name: "Push the branch" })).toBeDisabled();
    const lines = within(canvas.getByRole("figure", { name: "Changed lines" }));
    await userEvent.tab();
    await expect(lines.getByRole("button", { name: /^Copy/ })).toHaveFocus();
    await userEvent.tab();
    await expect(lines.getByText(/ci\.yml/).closest("pre")).toHaveFocus();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Allow CI files" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Don't" })).toHaveFocus();
    expectFocusInSight();
  },
};

/**
 * A merge of `main` into an integration branch no rule protects (#8747): the row says so and
 * offers Protect this branch beside the push. Tab walks the changed lines, the push, then Protect
 * this branch, and Don't.
 */
export const CiFilePushOffersToProtectItsBranch: Story = {
  args: { act: CI_PUSH_MERGED },
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByText(/This push merges m75-policy/)).toBeInTheDocument();
    const lines = within(canvas.getByRole("figure", { name: "Changed lines" }));
    await userEvent.tab();
    await expect(lines.getByRole("button", { name: /^Copy/ })).toHaveFocus();
    await userEvent.tab();
    await expect(lines.getByText(/policy-nightly\.yml|ci\.yml/).closest("pre")).toHaveFocus();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Push the branch" })).toHaveFocus();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Protect this branch" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByText("Protected; the chat was told to push again")).toBeInTheDocument(),
    );
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Don't" })).toHaveFocus();
  },
};

/** A fork: the source and the person's own account, the only place it goes. */
export const Fork: Story = {
  args: { act: FORK },
  play: async ({ canvas }) => {
    await expect(canvas.getByText("your own account, aaron")).toBeInTheDocument();
    await expect(canvas.getByRole("button", { name: "Fork it" })).toBeInTheDocument();
  },
};

/** The first press asks once more, and Enter on the second makes it: Cancel takes it back. */
export const AsksOnceMore: Story = {
  args: { act: TAG },
  play: async ({ canvas, userEvent }) => {
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText(onceMoreSaid(TAG))).toBeInTheDocument());
    await expect(canvas.getByRole("button", { name: "Yes, make the tag" })).toBeInTheDocument();
    const cancel = canvas.getByRole("button", { name: "Cancel" });
    await userEvent.click(cancel);
    await waitFor(() => expect(canvas.queryByText(onceMoreSaid(TAG))).toBeNull());
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByText("Made, with the nonce the first press returned")).toBeInTheDocument(),
    );
  },
};
