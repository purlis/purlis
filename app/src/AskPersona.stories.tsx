// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { AskPersona } from "./AskPersona";
import type { AskPlaces } from "./bindings";
import { untilFocused } from "./stories.testkit";

/** A chat that works in its workspace's one repo, asking a persona that isolates. */
const ISOLATES: AskPlaces = {
  isolates: true,
  branch: { repos: ["api"], stands_in: "api", refused: null },
};

/** A chat that works in no repo, asking the same persona: the core's own sentence. */
const IN_NO_REPO: AskPlaces = {
  isolates: true,
  branch: {
    repos: [],
    stands_in: null,
    refused:
      "That chat works in no repo, so there is none to cut a branch of its own from. Choose that chat's folder, or ask from a chat that works in a repo.",
  },
};

/** What the core says, the same function for each draw of a story, as the window's is. */
const says = (places: AskPlaces) => {
  const said = Promise.resolve(places);
  return () => said;
};

/**
 * **Ask a persona…** (#1438): a task for a persona, from the chat you are in. "Where it works"
 * is one control (#9733): the person's pick wins, and the persona's default only fills silence.
 */
const meta: Meta<typeof AskPersona> = {
  title: "AskPersona",
  component: AskPersona,
  // The dialog draws over the page, outside the story's frame.
  parameters: { screenshot: "page" },
  args: {
    persona: "devops",
    chat: "steward 3",
    workspaces: ["runners", "docs"],
    prefill: {
      name: "check the runner image",
      ask: "Why does the nightly image build fail?",
    },
    asking: false,
    onAsk: fn(),
    onCancel: fn(),
  },
};
export default meta;
type Story = StoryObj<typeof AskPersona>;

const radio = (page: ReturnType<typeof within>, name: string) =>
  page.findByRole<HTMLInputElement>("radio", { name });

/** A persona that isolates opens on the branch. The keyboard goes from the question to the
 *  picked place and up to this chat's folder, which is what is sent. */
export const AnIsolatingPersona: Story = {
  args: { readPlaces: says(ISOLATES) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement.ownerDocument.body);
    const branch = await radio(page, "A branch of its own there");
    await waitFor(() => expect(branch).toBeChecked());
    await untilFocused(() => page.getByLabelText("What to ask"), "It starts on the question");
    await userEvent.tab();
    await expect(branch).toHaveFocus();
    await userEvent.keyboard("{ArrowUp}");
    await expect(await radio(page, "This chat's folder")).toBeChecked();
    await userEvent.click(page.getByRole("button", { name: "Ask devops" }));
    await expect(args.onAsk).toHaveBeenCalledWith(
      "check the runner image",
      "Why does the nightly image build fail?",
      "here",
    );
    // Back on the persona's own default, which is what the picture shows.
    await userEvent.click(branch);
    await expect(branch).toBeChecked();
  },
};

/** The same persona asked from a chat that works in no repo: this chat's folder is picked, the
 *  branch is off, and the dialog says why. The keyboard passes the branch by. */
export const AnIsolatingPersonaInNoRepo: Story = {
  args: { readPlaces: says(IN_NO_REPO) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const branch = await radio(page, "A branch of its own there");
    await waitFor(() => expect(branch).toBeDisabled());
    const here = await radio(page, "This chat's folder");
    await expect(here).toBeChecked();
    await untilFocused(() => page.getByLabelText("What to ask"), "It starts on the question");
    await userEvent.tab();
    await expect(here).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    await expect(await radio(page, "Another workspace")).toBeChecked();
    await userEvent.keyboard("{ArrowUp}");
    await expect(here).toBeChecked();
  },
};
