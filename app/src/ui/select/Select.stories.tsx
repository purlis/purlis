// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The select and combobox families** (#2906): a select holding a value, one holding nothing
 * with its placeholder, its list open from the keyboard, a long list filtered, each size, an
 * unavailable select with its reason, a refused one with why (#3110), a settings row (the
 * prototype's), and a combobox with its suggestions, unavailable and refused. Each is drawn, held
 * to axe, walked by the keyboard and compared with its baseline in Chromium and WebKit
 * (`docs/component-stories.md`). A list draws outside its frame, so each picture is the page's.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, screen, waitFor, within } from "storybook/test";
import { Search } from "lucide-react";
import { expectFocusInSight, untilFocused } from "../../stories.testkit";
import { Button } from "../button/Button";
import { TextField } from "../field/Field";
import { ComboBox } from "./ComboBox";
import { FILTERED_FROM, SELECT_SIZES, Select, type SelectOption, type SelectProps } from "./Select";

const HARNESSES: SelectOption[] = [
  { value: "claude", label: "Claude Code" },
  { value: "codex", label: "Codex" },
  { value: "opencode", label: "OpenCode" },
  { value: "aider", label: "Aider", isDisabled: true, tooltip: "Aider is not installed" },
];

const WORKSPACES: SelectOption[] = [
  { value: "", label: "Every workspace" },
  ...[
    "smart-ide",
    "devops",
    "docs",
    "runners",
    "billing",
    "design",
    "website",
    "mobile",
    "research",
    "support",
    "infra",
  ].map((name) => ({ value: name, label: name })),
];

/** A select that holds its own value, so the keyboard can change it, and says what it holds. */
function Held({
  start,
  ...props
}: Omit<SelectProps, "value" | "onValueChange"> & { start?: string }) {
  const [value, setValue] = useState(start ?? "");
  return (
    <div style={{ display: "grid", gap: "var(--space-3)", justifyItems: "start" }}>
      <Select {...props} value={value} onValueChange={setValue} />
      <p role="status" style={{ margin: 0 }}>
        Holds {value === "" ? "nothing" : value}
      </p>
    </div>
  );
}

const meta = {
  component: Held,
  args: { "aria-label": "Harness", options: HARNESSES, start: "claude" },
  parameters: { screenshot: "page" },
} satisfies Meta<typeof Held>;

export default meta;
type Story = StoryObj<typeof meta>;

/** How long a list may take to go: WebKit draws the next frame late in a busy run. */
const CLOSES = { timeout: 3_000 };

/** The select named `name`: React Aria names its button by what it holds, then by its own name. */
const theSelect = (canvas: { getByRole: typeof screen.getByRole }, name: string) =>
  canvas.getByRole("button", { name: new RegExp(`${name}$`) });

/** Tab lands on the select with its ring in sight, showing what it holds and its chevron. */
export const Picked: Story = {
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Harness");
    await expect(select).toHaveTextContent("Claude Code");
    await userEvent.tab();
    await untilFocused(() => select, "Picked: Tab onto the select");
    expectFocusInSight();
  },
};

/** Nothing picked: the placeholder, in the quiet tier (R64). */
export const Placeholder: Story = {
  args: { start: "nowhere", placeholder: "Move to…" },
  play: async ({ canvas }) => {
    const select = theSelect(canvas, "Harness");
    await expect(within(select).getByText("Move to…")).toBeVisible();
  },
};

/**
 * **Its list, from the keyboard**: Enter opens it on what it holds, Escape closes it and leaves
 * the value, the arrows move and stop at the end, on an option out of reach that says why under
 * its words, where Enter picks nothing (D-2906-11); the baseline shows it open on that option.
 */
export const ItsList: Story = {
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Harness");
    await userEvent.tab();
    await untilFocused(() => select, "Its list: Tab onto the select");
    await userEvent.keyboard("{Enter}");
    const list = await screen.findByRole("listbox");
    await untilFocused(
      () => within(list).getByRole("option", { name: "Claude Code" }),
      "Its list: Enter opens it on what it holds",
    );
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await untilFocused(() => select, "Its list: Escape gives the keyboard back");
    await expect(canvas.getByRole("status")).toHaveTextContent("Holds claude");
    await userEvent.keyboard("{Enter}");
    const again = await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}");
    // Aider is out of reach and says why: the arrows stop on it, at the end of the list.
    const aider = within(again).getByRole("option", { name: "Aider" });
    await untilFocused(() => aider, "Its list: the arrows stop on the last option");
    await expect(aider).toHaveAccessibleDescription("Aider is not installed");
    await userEvent.keyboard("{Enter}");
    await expect(screen.getByRole("listbox")).toBeVisible();
    await expect(canvas.getByRole("status")).toHaveTextContent("Holds claude");
    expectFocusInSight();
  },
};

/** Enter picks the option the keyboard is on, and the list closes with the keyboard back. */
export const Picks: Story = {
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Harness");
    await userEvent.tab();
    await untilFocused(() => select, "Picks: Tab onto the select");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(canvas.getByRole("status")).toHaveTextContent("Holds codex");
    await untilFocused(() => select, "Picks: the keyboard is back on the select");
  },
};

/**
 * **A long list is filtered** ({@link FILTERED_FROM} options or more): it opens with its filter
 * holding the keyboard, and what is typed narrows it; Escape from the filter closes the list,
 * leaves the value and gives the keyboard back; the baseline shows it narrowed.
 */
export const Filtered: Story = {
  args: { "aria-label": "Workspace", options: WORKSPACES, start: "" },
  play: async ({ canvas, userEvent }) => {
    await expect(WORKSPACES.length).toBeGreaterThanOrEqual(FILTERED_FROM);
    const select = theSelect(canvas, "Workspace");
    await userEvent.tab();
    await untilFocused(() => select, "Filtered: Tab onto the select");
    const narrowed = async (step: string) => {
      await userEvent.keyboard("{Enter}");
      const filter = await screen.findByRole("textbox", { name: "Filter" });
      await untilFocused(() => filter, `Filtered: the filter takes the keyboard (${step})`);
      await userEvent.keyboard("dev");
      const list = screen.getByRole("listbox");
      await waitFor(() =>
        expect(
          within(list)
            .getAllByRole("option")
            .map((one) => one.textContent),
        ).toEqual(["devops"]),
      );
    };
    await narrowed("first");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await untilFocused(() => select, "Filtered: Escape gives the keyboard back");
    await expect(canvas.getByRole("status")).toHaveTextContent("Holds nothing");
    await narrowed("again");
    await userEvent.keyboard("{ArrowDown}");
    expectFocusInSight();
  },
};

/** Entries a person keeps, vault by vault: a select of groups (#5073). */
const ENTRIES: SelectOption[] = [
  { value: "own/GITHUB_TOKEN", label: "GITHUB_TOKEN", group: "own" },
  { value: "own/STRIPE_KEY", label: "STRIPE_KEY", group: "own" },
  { value: "team/DB_PASSWORD", label: "DB_PASSWORD", group: "team" },
  { value: "team/STRIPE_KEY", label: "STRIPE_KEY", group: "team" },
  {
    value: "prod/",
    label: "Its keys could not be listed",
    group: "prod",
    isDisabled: true,
    tooltip: "1Password is locked",
  },
];

/**
 * **Options in groups** (#5073): each group under its name, a filter on top that narrows within
 * them and leaves out a group nothing in matches; the baseline shows it narrowed to one group.
 */
export const Grouped: Story = {
  args: { "aria-label": "Entry", options: ENTRIES, start: "", filtered: true },
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Entry");
    await userEvent.tab();
    await untilFocused(() => select, "Grouped: Tab onto the select");
    await userEvent.keyboard("{Enter}");
    const filter = await screen.findByRole("textbox", { name: "Filter" });
    await untilFocused(() => filter, "Grouped: the filter takes the keyboard");
    const list = screen.getByRole("listbox");
    await expect(within(list).getAllByRole("group")).toHaveLength(3);
    await userEvent.keyboard("stripe");
    await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(2));
    await expect(within(list).getAllByRole("group")).toHaveLength(2);
    await userEvent.keyboard("{ArrowDown}");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(canvas.getByRole("status")).toHaveTextContent(/Holds (own|team)\/STRIPE_KEY/);
  },
};

/** **A row that makes an option** (`stays`, #3186): under the groups and in none, drawn whatever
 *  the filter holds. */
export const GroupedWithARowThatMakes: Story = {
  args: {
    "aria-label": "Entry",
    options: [...ENTRIES, { value: "new", label: "New secret…", stays: true }],
    start: "",
    filtered: true,
  },
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Entry");
    await userEvent.tab();
    await untilFocused(() => select, "GroupedWithARowThatMakes: Tab onto the select");
    await userEvent.keyboard("{Enter}");
    const filter = await screen.findByRole("textbox", { name: "Filter" });
    await untilFocused(() => filter, "GroupedWithARowThatMakes: the filter takes the keyboard");
    const list = screen.getByRole("listbox");
    await userEvent.keyboard("zzz");
    await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(1));
    await expect(within(list).queryAllByRole("group")).toHaveLength(0);
    await userEvent.keyboard("{ArrowDown}");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(canvas.getByRole("status")).toHaveTextContent("Holds new");
  },
};

/** Each size, one select to a row: sm 24, md 28, lg 32 and touch, at least 44 (#10100). */
export const Sizes: Story = {
  render: () => (
    <div style={{ display: "grid", gap: "var(--space-4)", justifyItems: "start" }}>
      {SELECT_SIZES.map((size) => (
        <Held
          key={size}
          aria-label={`Harness, ${size}`}
          size={size}
          options={HARNESSES}
          start="claude"
        />
      ))}
    </div>
  ),
  play: async ({ canvas, userEvent }) => {
    for (const size of SELECT_SIZES) {
      await userEvent.tab();
      await untilFocused(() => theSelect(canvas, `Harness, ${size}`), `Sizes: Tab onto ${size}`);
      expectFocusInSight();
    }
  },
};

/** **The phone's search and its filter** (#10100): a touch search over the whole width, then a
 *  touch select under it, each at least 44 CSS px tall and of one height. */
function SearchAndFilter() {
  const [query, setQuery] = useState("");
  const [project, setProject] = useState("");
  return (
    <div role="search" style={{ display: "grid", gap: "var(--space-3)", inlineSize: "22rem" }}>
      <TextField
        type="search"
        size="touch"
        aria-label="Search chats"
        placeholder="Search chats"
        icon={<Search aria-hidden="true" />}
        value={query}
        onChange={setQuery}
      />
      <Select
        size="touch"
        aria-label="Project"
        value={project}
        onValueChange={setProject}
        options={[
          { value: "", label: "All projects" },
          { value: "shop", label: "shop" },
          { value: "website", label: "website" },
        ]}
      />
      <p role="status" style={{ margin: 0 }}>
        Shows {project === "" ? "every project" : project}
      </p>
    </div>
  );
}

/**
 * **A touch select under a touch search** (#10100): both a finger's height, one height; Tab goes
 * from the search to the select, Enter opens its list on what it holds, ↓ and Enter pick, and the
 * list closes with the pick made.
 */
export const TouchUnderASearch: Story = {
  render: () => <SearchAndFilter />,
  play: async ({ canvas, userEvent }) => {
    const search = canvas.getByRole("searchbox", { name: "Search chats" });
    const box = search.parentElement as HTMLElement;
    const select = theSelect(canvas, "Project");
    await expect(select).toHaveAttribute("data-size", "touch");
    await expect(select.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
    await expect(select.getBoundingClientRect().height).toBe(box.getBoundingClientRect().height);
    await userEvent.tab();
    await untilFocused(() => search, "TouchUnderASearch: Tab into the search");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(() => select, "TouchUnderASearch: Tab onto the select");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const list = await screen.findByRole("listbox");
    await untilFocused(
      () => within(list).getByRole("option", { name: "All projects" }),
      "TouchUnderASearch: Enter opens it on what it holds",
    );
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(
      () => within(list).getByRole("option", { name: "shop" }),
      "TouchUnderASearch: ↓ moves to the next project",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(canvas.getByRole("status")).toHaveTextContent("Shows shop");
  },
};

/** Unavailable, with its reason: kept in reach of the keyboard so its reason is heard, drawn in
 *  the faint tier, and it opens nothing. */
export const Unavailable: Story = {
  args: {
    isDisabled: true,
    tooltip: "purlis opens the project read-only and writes nothing to it.",
  },
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Harness");
    await expect(select).toHaveAttribute("aria-disabled", "true");
    await userEvent.tab();
    await untilFocused(() => select, "Unavailable: Tab onto the select, for its reason");
    await userEvent.keyboard("{Enter}");
    await expect(screen.queryByRole("listbox")).toBeNull();
  },
};

/** **Refused** (#3110, #3334): the form will not take what it holds. The danger colour on its edge,
 *  inside the box as a text field's, and nothing moves; the words that say why are the field's
 *  error line under it, heard as they land and with it, and it still opens from the keyboard. */
export const Refused: Story = {
  render: () => {
    function Refusing() {
      const [value, setValue] = useState("");
      return (
        <div style={{ display: "grid", inlineSize: "20rem" }}>
          <Select
            aria-label="Harness"
            value={value}
            options={HARNESSES}
            placeholder="Pick a harness"
            error={value === "" ? "A persona needs a harness to run." : undefined}
            onValueChange={setValue}
          />
        </div>
      );
    }
    return <Refusing />;
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    const select = theSelect(canvas, "Harness");
    await expect(select).toHaveAttribute("aria-invalid", "true");
    await expect(select).toHaveAccessibleDescription("A persona needs a harness to run.");
    // Why is the field's error part, a live region, under the box.
    const line = canvasElement.querySelector(
      '[data-scope="field"][data-part="error"]:not([data-whole])',
    ) as HTMLElement;
    await expect(line).toHaveTextContent("A persona needs a harness to run.");
    await expect(line).not.toHaveAttribute("role");
    await expect(line).toHaveAttribute("aria-live", "polite");
    const box = select.getBoundingClientRect();
    await userEvent.tab();
    await untilFocused(() => select, "Invalid: Tab onto the select");
    // Still a select: Enter opens its list and Escape closes it, the value as it was.
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await untilFocused(() => select, "Invalid: Escape leaves the keyboard on the select");
    await expect(select).toHaveAttribute("aria-invalid", "true");
    // A colour only: the box is the size it was. The baseline: refused, with the ring.
    const after = select.getBoundingClientRect();
    await expect([after.width, after.height]).toEqual([box.width, box.height]);
    expectFocusInSight();
  },
};

/**
 * **A settings row** (`prototype/settings-page`, R64): the label column with its help under it,
 * and the select in the control column, at most 320 px wide.
 */
export const InASettingsRow: Story = {
  render: () => {
    function Row() {
      const [value, setValue] = useState("claude");
      return (
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "minmax(180px, 38%) minmax(0, 1fr)",
            gap: "var(--space-2) var(--space-6)",
            inlineSize: "40rem",
          }}
        >
          <div>
            <label
              id="harness-label"
              htmlFor="harness"
              style={{ fontWeight: "var(--font-weight-medium)" }}
            >
              Default harness
            </label>
            <p id="harness-help" style={{ margin: 0, color: "var(--text-quiet)" }}>
              What a new chat runs.
            </p>
          </div>
          <div style={{ maxInlineSize: "20rem" }}>
            <Select
              id="harness"
              aria-labelledby="harness-label"
              aria-describedby="harness-help"
              className="w-full"
              value={value}
              options={HARNESSES}
              onValueChange={setValue}
            />
          </div>
        </div>
      );
    }
    return <Row />;
  },
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Default harness");
    await expect(select).toHaveAccessibleDescription("What a new chat runs.");
    await userEvent.tab();
    await untilFocused(() => select, "In a settings row: Tab onto the select");
    expectFocusInSight();
  },
};

/** **A required select** (#9812): the button says it must be picked in its description, after
 *  its row's help, and draws nothing more. Tab reaches it, Enter opens it, the arrows move and
 *  Enter picks. */
export const Required: Story = {
  render: () => (
    <div style={{ display: "grid", gap: "var(--space-2)", inlineSize: "20rem" }}>
      <p id="repo-help" style={{ margin: 0, color: "var(--text-quiet)" }}>
        Cut from the branch its remote names as the default.
      </p>
      <Held
        aria-label="Repo"
        aria-describedby="repo-help"
        placeholder="Choose a repo"
        options={[
          { value: "purlis", label: "purlis" },
          { value: "runner-image", label: "runner-image" },
        ]}
        isRequired
      />
    </div>
  ),
  play: async ({ canvas, userEvent }) => {
    const select = theSelect(canvas, "Repo");
    await expect(select).toHaveAccessibleDescription(
      "Cut from the branch its remote names as the default. Required",
    );
    await userEvent.tab();
    await untilFocused(() => select, "Required: Tab onto the select");
    await userEvent.keyboard("{Enter}");
    const list = await screen.findByRole("listbox");
    await untilFocused(
      () => within(list).getByRole("option", { name: "purlis" }),
      "Required: Enter opens it on its first option, as it holds none",
    );
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(
      () => within(list).getByRole("option", { name: "runner-image" }),
      "Required: the arrows move in its list",
    );
    await userEvent.keyboard("{ArrowUp}");
    await untilFocused(
      () => within(list).getByRole("option", { name: "purlis" }),
      "Required: back on the first option",
    );
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(canvas.getByRole("status")).toHaveTextContent("Holds purlis");
    await untilFocused(() => select, "Required: the keyboard is back on the select");
  },
};

/** **A combobox**: typing opens what it suggests and narrows it; ↓ moves into it, Enter writes the
 *  one the keyboard is on into the box. */
export const Suggestions: Story = {
  render: () => {
    function Box() {
      const [value, setValue] = useState("");
      return (
        <div style={{ inlineSize: "20rem" }}>
          <ComboBox
            label="Add a skill"
            suggestions={[
              "purlis:purlis-handoff",
              "purlis:purlis-persona",
              "deploy",
              "superpowers:tdd",
            ]}
            value={value}
            onChange={setValue}
            placeholder="Its name, as the Skill studio lists it"
          />
        </div>
      );
    }
    return <Box />;
  },
  play: async ({ canvas, userEvent }) => {
    const box = canvas.getByRole("combobox", { name: "Add a skill" });
    await userEvent.tab();
    await untilFocused(() => box, "Suggestions: Tab into the box");
    await userEvent.keyboard("purlis");
    const list = await screen.findByRole("listbox");
    await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(2));
    // Escape closes the suggestions and keeps what was typed, the keyboard still in the box.
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(box).toHaveValue("purlis");
    await untilFocused(() => box, "Suggestions: Escape keeps the keyboard in the box");
    await userEvent.keyboard("{ArrowDown}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(box).toHaveValue("purlis:purlis-persona"));
    await userEvent.keyboard("{Backspace>7/}");
    await waitFor(() => expect(screen.getByRole("listbox")).toBeVisible());
    expectFocusInSight();
  },
};

/** **An unavailable combobox**: its words and its chevron in the faint tier, out of the Tab
 *  sequence, and nothing moves. */
export const UnavailableSuggestions: Story = {
  render: () => (
    <div style={{ display: "grid", gap: "var(--space-4)", inlineSize: "20rem" }}>
      <ComboBox
        label="Add a skill"
        suggestions={["purlis:purlis-handoff"]}
        value="purlis:purlis-handoff"
        onChange={() => {}}
        isDisabled
      />
      <Button>After</Button>
    </div>
  ),
  play: async ({ canvas, userEvent }) => {
    const box = canvas.getByRole("combobox", { name: "Add a skill" });
    await expect(box).toBeDisabled();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "After" }),
      "Unavailable: Tab passes it",
    );
  },
};

/** **A refused combobox** (#3110, #3334): what is typed is not one it allows. The danger colour on
 *  its edge, as a text field's, the words that say why the field's error line, heard as they land
 *  while the person types, and its suggestions still open from the keyboard. */
export const RefusedSuggestions: Story = {
  render: () => {
    function Box() {
      const SKILLS = ["purlis:purlis-handoff", "purlis:purlis-persona", "deploy"];
      const [value, setValue] = useState("no-such-skill");
      const refused = value !== "" && !SKILLS.includes(value);
      return (
        <div style={{ display: "grid", inlineSize: "20rem" }}>
          <ComboBox
            label="Add a skill"
            suggestions={SKILLS}
            value={value}
            onChange={setValue}
            error={refused ? "ops has no skill by that name." : undefined}
          />
        </div>
      );
    }
    return <Box />;
  },
  play: async ({ canvas, canvasElement, userEvent }) => {
    const box = canvas.getByRole("combobox", { name: "Add a skill" });
    await expect(box).toHaveAttribute("aria-invalid", "true");
    await expect(box).toHaveAccessibleDescription("ops has no skill by that name.");
    const line = canvasElement.querySelector(
      '[data-scope="field"][data-part="error"]:not([data-whole])',
    ) as HTMLElement;
    await expect(line).toHaveTextContent("ops has no skill by that name.");
    await expect(line).toHaveAttribute("aria-live", "polite");
    const root = box.closest('[data-scope="combobox"][data-part="root"]') as HTMLElement;
    await expect(root).toHaveAttribute("data-invalid");
    const before = root.getBoundingClientRect();
    await userEvent.tab();
    await untilFocused(() => box, "Invalid suggestions: Tab into the box");
    await userEvent.keyboard("{ArrowDown}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull(), CLOSES);
    await expect(box).toHaveAttribute("aria-invalid", "true");
    // A colour only: the box is the size it was.
    const after = root.getBoundingClientRect();
    await expect([after.width, after.height]).toEqual([before.width, before.height]);
    expectFocusInSight();
  },
};
