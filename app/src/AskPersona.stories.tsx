// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { AskPersona } from "./AskPersona";
import type { AskPlace, AskPlaces } from "./bindings";
import { untilFocused } from "./stories.testkit";

const place = (workspace: string | null, over: Partial<AskPlace> = {}): AskPlace => ({
  workspace,
  refused: null,
  branch: { repos: ["purlis"], stands_in: null, refused: null },
  pool: null,
  pool_refused: null,
  no_pool: null,
  ...over,
});

const RUNNERS = place("runners", {
  branch: { repos: ["purlis", "runner-image"], stands_in: null, refused: null },
  pool: "ci",
});
const POOLS = ["ci", "gpu"].map((pool) => ({ pool, offered: true, said: null }));

/** A chat that works in its workspace's one repo, asking a persona that isolates. */
const ISOLATES: AskPlaces = {
  isolates: true,
  here: place("smart-ide", {
    branch: { repos: ["purlis"], stands_in: "purlis", refused: null },
  }),
  workspaces: [place("docs"), RUNNERS],
  pools: [],
  asker_on: null,
};

/** A chat that works in no repo, asking the same persona: the core's own sentence. */
const IN_NO_REPO: AskPlaces = {
  ...ISOLATES,
  here: place("smart-ide", {
    branch: {
      repos: [],
      stands_in: null,
      refused:
        "That chat works in no repo, so there is none to cut a branch of its own from. Choose that chat's folder, or ask from a chat that works in a repo.",
    },
  }),
};

/** A chat in its workspace's own folder, over two clones. */
const SEVERAL: AskPlaces = {
  ...ISOLATES,
  isolates: false,
  here: place("smart-ide", {
    branch: { repos: ["purlis", "purlis-plane"], stands_in: null, refused: null },
  }),
};

/** A chat at the project's root, which no pool takes. */
const AT_THE_ROOT: AskPlaces = {
  ...IN_NO_REPO,
  isolates: false,
  here: {
    ...IN_NO_REPO.here,
    workspace: null,
    no_pool: "A chat at the project's root runs on this machine, so it can't run on a pool.",
  },
  pools: POOLS,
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

const radio = (page: ReturnType<typeof within>, name: string) => page.findByRole("radio", { name });

/** A radio once the core has said what can be picked: until then the group is off. */
const radioOn = async (page: ReturnType<typeof within>, name: string) => {
  const found = await radio(page, name);
  await waitFor(() => expect(found).toBeEnabled());
  return found;
};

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
      { picked: null, shown: null },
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
    const here = await radioOn(page, "This chat's folder");
    await expect(here).toBeChecked();
    await expect(await radio(page, "A branch of its own there")).toBeDisabled();
    await untilFocused(() => page.getByLabelText("What to ask"), "It starts on the question");
    await userEvent.tab();
    await expect(here).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    await expect(await radio(page, "Another workspace")).toBeChecked();
    await userEvent.keyboard("{ArrowUp}");
    await expect(here).toBeChecked();
  },
};

/** Opens the select the keyboard is on and picks `name` from its list. */
async function pickHere(page: ReturnType<typeof within>, name: string) {
  await userEvent.keyboard("{Enter}");
  await userEvent.click(await page.findByRole("option", { name }));
  await waitFor(() => expect(page.queryByRole("listbox")).toBeNull());
}

/** Presses the button `name` from the keyboard, which leaves no hover on it: a press of the
 *  pointer's does or doesn't, run to run, and the picture is of the button after it. */
async function pressOnTheKeyboard(page: ReturnType<typeof within>, name: string) {
  const button = page.getByRole("button", { name });
  button.focus();
  await untilFocused(() => button, `The keyboard is on ${name}`);
  await userEvent.keyboard("{Enter}");
}

/** Several repos and none chosen: the keyboard goes from the picked radio straight to the unset
 *  select, and the summary says what is missing while Ask is off (#3912). */
export const SeveralReposNoneChosen: Story = {
  args: { readPlaces: says(SEVERAL) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await untilFocused(() => page.getByLabelText("What to ask"), "It starts on the question");
    const here = await radioOn(page, "This chat's folder");
    await userEvent.tab();
    await expect(here).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    await expect(await radio(page, "A branch of its own there")).toBeChecked();
    await userEvent.tab();
    await untilFocused(() => page.getByLabelText("Repo"), "Tab reaches the unset select");
    await waitFor(() => expect(page.getByText("Choose a repo.")).toBeVisible());
    await expect(page.getByRole("button", { name: "Ask devops" })).toBeDisabled();
  },
};

/** The same, with a repo chosen: Ask is on, and sends that repo. */
export const SeveralReposOneChosen: Story = {
  args: { readPlaces: says(SEVERAL) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement.ownerDocument.body);
    await userEvent.click(await radioOn(page, "A branch of its own there"));
    page.getByLabelText("Repo").focus();
    await pickHere(page, "purlis-plane");
    await pressOnTheKeyboard(page, "Ask devops");
    await expect(args.onAsk).toHaveBeenCalledWith(
      "check the runner image",
      "Why does the nightly image build fail?",
      "worktree:purlis-plane",
      { picked: null, shown: null },
    );
  },
};

/** A default of this machine: Runs on says what it comes to, and the button names no pool. */
export const RunsOnThisMachine: Story = {
  args: { readPlaces: says({ ...SEVERAL, pools: POOLS }) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const runsOn = await page.findByLabelText("Runs on");
    await expect(runsOn).toHaveTextContent("Workspace default (this machine)");
    await expect(page.getByRole("button", { name: "Ask devops" })).toBeEnabled();
  },
};

/** Another workspace, whose default is a pool: the default, the summary and the button follow
 *  the workspace picked, and a branch there asks for its repo (#9727). */
export const AnotherWorkspaceOnAPool: Story = {
  args: { readPlaces: says({ ...SEVERAL, pools: POOLS }) },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement.ownerDocument.body);
    await userEvent.click(await radioOn(page, "Another workspace"));
    await waitFor(() => expect(page.getByText("Choose a workspace.")).toBeVisible());
    page.getByLabelText("Workspace").focus();
    await pickHere(page, "docs");
    await expect(page.getByLabelText("Runs on")).toHaveTextContent(
      "Workspace default (this machine)",
    );
    await pickHere(page, "runners");
    await expect(page.getByLabelText("Runs on")).toHaveTextContent("Workspace default (pool ci)");
    await userEvent.tab();
    await expect(page.getByRole("checkbox", { name: "A branch of its own there" })).toHaveFocus();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(page.getByText("Choose a repo.")).toBeVisible());
    await userEvent.tab();
    await pickHere(page, "runner-image");
    await pressOnTheKeyboard(page, "Ask devops on pool ci");
    await expect(args.onAsk).toHaveBeenCalledWith(
      "check the runner image",
      "Why does the nightly image build fail?",
      "workspace:runners:worktree:runner-image",
      { picked: null, shown: "ci" },
    );
  },
};

/** Asked at the project's root with a pool picked: this chat's folder is off there, with the
 *  core's sentence, and the keyboard passes it by (#9727). */
export const OffOnAPool: Story = {
  args: { readPlaces: says(AT_THE_ROOT) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const elsewhere = await radioOn(page, "Another workspace");
    await userEvent.click(elsewhere);
    page.getByLabelText("Workspace").focus();
    await pickHere(page, "docs");
    page.getByLabelText("Runs on").focus();
    await pickHere(page, "Pool gpu");
    await expect(page.getByRole("button", { name: "Ask devops on pool gpu" })).toBeEnabled();
    await expect(await radio(page, "This chat's folder")).toBeDisabled();
    elsewhere.focus();
    await userEvent.keyboard("{ArrowUp}");
    await expect(elsewhere).toBeChecked();
  },
};

/** The core refused: what was typed and picked stays, and its own sentence says why. */
export const TheCoreRefused: Story = {
  args: {
    readPlaces: says(ISOLATES),
    trouble:
      "Persona 'devops' is still a draft, and a draft persona runs no chat. Finish its definition first.",
  },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await expect(await page.findByRole("alert")).toHaveTextContent("is still a draft");
    await waitFor(async () => expect(await radio(page, "A branch of its own there")).toBeChecked());
    await untilFocused(() => page.getByLabelText("What to ask"), "It starts on the question");
  },
};

/** While the core asks, Ask is unavailable and keeps the keyboard, so a refusal finds it where
 *  it was pressed; a second press sends nothing (#9822). */
export const WhileItAsks: Story = {
  args: { readPlaces: says(ISOLATES), asking: true },
  play: async ({ canvasElement, args }) => {
    const page = within(canvasElement.ownerDocument.body);
    await untilFocused(() => page.getByLabelText("What to ask"), "It starts on the question");
    const asking = page.getByRole("button", { name: "Asking devops…" });
    // Disabled until the core has said where it can work; then only unavailable.
    await waitFor(() => expect(asking).not.toBeDisabled());
    await expect(asking).toHaveAttribute("aria-disabled", "true");
    // Tab walks from the question to Ask: the places, then Cancel.
    for (let step = 0; step < 8 && document.activeElement !== asking; step++)
      await userEvent.tab();
    await untilFocused(() => asking, "Tab reaches Ask while it asks");
    await userEvent.keyboard("{Enter}");
    await expect(args.onAsk).not.toHaveBeenCalled();
    await expect(asking).toHaveFocus();
  },
};
