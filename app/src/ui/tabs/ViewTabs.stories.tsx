// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A view tab and its view, as one piece** (#3147, the operator's ruling of 2026-10-24): the
 * session tabs docked on the content panel, a view's tab chosen, and under it the view's pane
 * with no title of its own. The tab is the view's name; the view starts on the fill the chosen
 * tab joins, with no band of its own; the pane's actions (split side by side, split stacked,
 * close) are the chat pane's own cluster in the chat pane's place (`PaneHead`, `PaneActions`),
 * and a view's first row keeps their room. The content panel is the chosen tab's panel, named
 * by it.
 *
 * Settings, a vault, a persona and the shared memory, each in every cell of the theme matrix
 * (Purlis and Purlis Classic, `docs/component-stories.md`). The frame, the first row and the
 * pane's actions are the window's own components and classes; what each view lists under its
 * first row is a stand-in in the window's own classes and parts, as `PaneBand.stories.tsx`
 * stands in for a terminal: a view's page cannot ask the core for what it reads.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import type { ComponentType, ReactNode } from "react";
import { expect, waitFor, within } from "storybook/test";
import { Archive, Brain, FileCode, KeyRound, Settings2, UserRound, X } from "lucide-react";
import { PaneActions, PaneHead } from "../../LayoutPanes";
import { HeadingOffer } from "../../PanelSection";
import type { Offer } from "../../actions";
import { ChatMark } from "../chat-mark/ChatMark";
import { Field, SettingGroup, SettingRow, SettingsLayout } from "../../settings/components";
import { useTabIds } from "./TabStrip";
import { Button } from "../button/Button";
import {
  ControlBody,
  ControlCell,
  ControlColumn,
  ControlHead,
  ControlRow,
  ControlRowHeading,
  ControlTable,
} from "../table/ControlTable";
import { panelRoot } from "../panel/Panel";
import { editorToolbar, TabCell, tabPart, tabsPart, ToolbarFile } from "./Tabs";
import { expectFocusInSight, penFor, untilFocused } from "../../stories.testkit";

/** The view a story shows. */
type Shown = "settings" | "vault" | "persona" | "memory" | "file";

/** A view's pane's own rows of the catalogue, as the window's catalogue offers them. */
const PANE_OFFERS: Record<string, Offer> = {
  "pane.split.right": {
    id: "pane.split.right",
    title: "Split right",
    available: true,
    reason: "",
    does: { verb: "split", direction: "row" },
  },
  "pane.split.down": {
    id: "pane.split.down",
    title: "Split down",
    available: true,
    reason: "",
    does: { verb: "split", direction: "column" },
  },
  "pane.close": {
    id: "pane.close",
    title: "Close this view",
    available: true,
    reason: "",
    does: { verb: "closePane" },
  },
};

/** The shared store's `+` and archive, as the catalogue offers them on its list's first row. */
const NEW_MEMORY: Offer = {
  id: "memory.new:shared",
  title: "New shared memory",
  available: true,
  reason: "",
  does: { verb: "newMemory", scope: { kind: "shared" } },
};
const OPEN_ARCHIVE: Offer = {
  id: "memory.archived:shared",
  title: "Open the shared archive",
  available: true,
  reason: "",
  does: {
    verb: "openView",
    view: { from: null, view: "memory-archive", key: "shared" },
    title: "Shared archive",
  },
};

/** What each view's tab is called and marked with, as the window names its tabs. */
const TABS: Record<Shown, { title: string; mark: ComponentType<{ className?: string }> }> = {
  settings: { title: "Settings", mark: Settings2 },
  vault: { title: "forge", mark: KeyRound },
  persona: { title: "steward", mark: UserRound },
  memory: { title: "Shared memory", mark: Brain },
  file: { title: "purlis.toml", mark: FileCode },
};

/** Rows a view lists, each with a button at its end: what reaches the pane's right edge as the
 *  view scrolls, where the pane's actions are. */
function Rows({ names, action }: { names: readonly string[]; action: string }) {
  return (
    <ul className="panel-rows">
      {names.map((name) => (
        <li
          key={name}
          className="panel-row"
          // A row's own step above and below, so its button is a whole target from the next
          // one's in every density (WCAG 2.5.8).
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            paddingBlock: "var(--space-2)",
          }}
        >
          <span className="row-text">{name}</span>
          <Button size="sm">{action}</Button>
        </li>
      ))}
    </ul>
  );
}

/** Enough of them that every view scrolls in the story's frame. */
const MANY_ONCE = [
  "Charter defects go upstream",
  "Never pkill by name",
  "Separate PRs, not trains",
  "Merge only PRs tested on current main",
  "Follow main CI after every merge",
  "Grill and decide, escalate only major",
  "Never lose ideas or findings",
  "Throttle parallel agents by machine load",
  "Keychain prompts come from ad-hoc signing",
  "Tabs hold views, not only chats",
  "Dev releases are fine",
  "A stale PR is yours to land",
  "Sandbox defaults must not break standard tools",
  "One place for questions",
];
const MANY = [...MANY_ONCE, ...MANY_ONCE.map((one) => `${one}, again`)];

/** The view's first row, as `ViewPane` and `VaultTab` draw it: what can be done to what it is
 *  about, and the quiet words beside it. Settings draws its own (its levels). */
function FirstRow({ shown }: { shown: Shown }): ReactNode {
  const pressed = () => undefined;
  switch (shown) {
    case "settings":
    case "file":
      return null;
    case "vault":
      return (
        <div className="view-head">
          <span className="view-head-says">Keychain · 3 secrets</span>
          <Button size="sm">Delete vault…</Button>
        </div>
      );
    case "persona":
      return (
        <div className="view-head">
          <Button size="sm">Edit persona.md</Button>
          <Button size="sm">Profile…</Button>
          <Button size="sm">Delete persona…</Button>
        </div>
      );
    case "memory":
      return (
        <div className="view-head">
          <HeadingOffer offer={NEW_MEMORY} onPress={pressed} />
          <HeadingOffer offer={OPEN_ARCHIVE} onPress={pressed} mark={Archive} />
        </div>
      );
  }
}

/** What each view lists under its first row: a stand-in in the window's own classes. */
function Body({ shown }: { shown: Shown }): ReactNode {
  switch (shown) {
    case "settings":
      return (
        <SettingsLayout
          levels={[
            { id: "you", label: "You" },
            { id: "project", label: "Project" },
            { id: "workspace", label: "Workspace" },
          ]}
          level="project"
          onLevelChange={() => undefined}
          about="This project, for everyone who opens it. Never put a secret in its files: keep it in a vault and name it as vault:<vault>/<key>."
          groups={[
            { id: "general", label: "General" },
            { id: "chats", label: "Chats" },
            { id: "theme", label: "Theme" },
          ]}
          group="general"
          onGroupChange={() => undefined}
          filter=""
          onFilterChange={() => undefined}
        >
          {/* One page, as the tab draws one (#2919): its header, then rows enough to scroll
              under it. */}
          <SettingGroup
            label="General"
            help="What every chat in this project starts with."
            kept="Kept in purlis.toml, which your team sees."
            file="purlis.toml"
          >
            {[
              "Default workspace",
              "Default persona",
              "Default harness",
              "Update channel",
              "Version lock",
              "Branch folders",
              "Limits",
              "Editors",
              "Profiles",
              "Personas",
              "Workspaces",
              "Skills",
            ].map((label) => (
              <SettingRow
                key={label}
                label={label}
                help="What a chat starts on when nothing else names it."
                reset={{ label: "Reset", disabled: false, onReset: () => undefined }}
                control={(ids) => (
                  <Field kind="text" ids={ids} value="" onChange={() => undefined} />
                )}
              />
            ))}
          </SettingGroup>
        </SettingsLayout>
      );
    case "vault":
      return (
        <ControlTable aria-label="Secrets in forge">
          <ControlHead>
            <ControlColumn>Key</ControlColumn>
            <ControlColumn>Value</ControlColumn>
            <ControlColumn actions>Actions</ControlColumn>
          </ControlHead>
          <ControlBody>
            {MANY.map((_, at) => `SECRET_${at + 1}`).map((key) => (
              <ControlRow key={key}>
                <ControlRowHeading>
                  <code>{key}</code>
                </ControlRowHeading>
                <ControlCell>••••••••</ControlCell>
                <ControlCell actions>
                  <Button size="sm" aria-label={`Copy ${key}`}>
                    Copy
                  </Button>
                </ControlCell>
              </ControlRow>
            ))}
          </ControlBody>
        </ControlTable>
      );
    case "persona":
      return (
        <>
          <p>
            Keeps the project in order: routes work to the right persona, and closes what is done.
          </p>
          <dl>
            <dt>Profile</dt>
            <dd>default</dd>
            <dt>Memory</dt>
            <dd>14 memories</dd>
          </dl>
          <Rows names={MANY} action="Open" />
        </>
      );
    case "memory":
      return <Rows names={MANY} action="Open" />;
    case "file":
      // A file's own tab (`PieceFileTab`): its toolbar is its first row, the path alone in it,
      // and the code under it (R146, #3147).
      return (
        <div className="piece-file">
          <header {...editorToolbar("piece-files-head")}>
            <ToolbarFile path="~/IdeaProjects/purlis/purlis.toml" named={false} />
            <span className="piece-files-actions">
              <Button size="sm">Open in your editor</Button>
            </span>
          </header>
          <pre
            tabIndex={0}
            aria-label="purlis.toml's text"
            style={{
              flex: "1 1 auto",
              minBlockSize: 0,
              margin: 0,
              padding: "var(--space-5)",
              overflow: "auto",
              fontFamily: "var(--font-mono)",
            }}
          >
            {MANY.map((line, at) => `[memory.${at + 1}]\ntitle = "${line}"\n`).join("\n")}
          </pre>
        </div>
      );
  }
}

/** **The strip, docked on the content panel, a chat's tab and the chosen view's tab, and the
 *  view's pane under it**, as `LayoutPanes` and `ViewPane` draw it. */
function ViewTab({
  shown,
  width = 760,
  alone = false,
}: {
  shown: Shown;
  width?: number;
  /** Alone in its tab (#5318): no controls over it. Otherwise it is one side of a split. */
  alone?: boolean;
}) {
  const idOf = useTabIds();
  const { title, mark: Mark } = TABS[shown];
  const tabs = [
    { name: "steward 11", view: false },
    { name: title, view: true },
  ];
  const chosen = 1;
  return (
    <div className="editor" {...tabsPart("layout")} style={{ inlineSize: width, blockSize: 460 }}>
      <header className="bar" {...tabsPart("strip")}>
        <div className="tabs" data-strip="Chats">
          {/* The strip's tablist as `TabStripRow` draws it: empty, owning the tabs by id. */}
          <span
            className="strip-tablist"
            role="tablist"
            aria-label="Chats"
            aria-orientation="horizontal"
            aria-owns={tabs.map((_, at) => idOf(at)).join(" ")}
          />
          {tabs.map((tab, at) => (
            <TabCell
              key={tab.name}
              className="tab"
              variant={tab.view ? (shown === "file" ? "file" : "view") : "chat"}
              selected={at === chosen}
              first={at === 0}
            >
              <button
                type="button"
                role="tab"
                id={idOf(at)}
                aria-selected={at === chosen}
                tabIndex={at === chosen ? 0 : -1}
              >
                {tab.view ? (
                  <Mark className="tab-mark" aria-hidden="true" />
                ) : (
                  <ChatMark state="waiting" />
                )}
                <span className="tab-name" {...tabPart("label")}>
                  {tab.name}
                </span>
              </button>
              <button
                type="button"
                className="closer"
                {...tabPart("closer")}
                tabIndex={-1}
                aria-label={`Close ${tab.name}`}
              >
                <X aria-hidden="true" />
              </button>
            </TabCell>
          ))}
        </div>
      </header>
      <div
        className="panes"
        {...panelRoot("content")}
        role="tabpanel"
        aria-labelledby={idOf(chosen)}
      >
        {/* As the window's split group draws a pane (`react-resizable-panels`): a box of the
            panel's height, which the view's body scrolls inside. */}
        <div data-group="" style={{ display: "flex", blockSize: "100%" }}>
          <div style={{ flex: "1 1 0", minInlineSize: 0, blockSize: "100%" }}>
            <div className="pane-frame pane-viewed" data-focused="" data-testid="view frame">
              <PaneHead
                doing={
                  alone ? null : (
                    <PaneActions
                      pane={0}
                      offerFor={(id) => PANE_OFFERS[id]}
                      closeOf={() => PANE_OFFERS["pane.close"]}
                      onPaneDoes={() => undefined}
                    />
                  )
                }
              />
              <div className="pane view focused">
                <section className="view-pane" aria-label={title}>
                  <FirstRow shown={shown} />
                  <div className="view-body">
                    <Body shown={shown} />
                  </div>
                </section>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

const meta = {
  component: ViewTab,
} satisfies Meta<typeof ViewTab>;

export default meta;
type Story = StoryObj<typeof meta>;

const boxOf = (el: Element | null | undefined): DOMRect => (el as Element).getBoundingClientRect();

/** The pixels a field has left over once `words` are drawn in its font and letter spacing,
 *  inside its padding: below 0, its words are cut. */
function spareRoom(field: HTMLInputElement, words: string): number {
  const style = getComputedStyle(field);
  const room =
    field.clientWidth - parseFloat(style.paddingInlineStart) - parseFloat(style.paddingInlineEnd);
  const spacing = (parseFloat(style.letterSpacing) || 0) * words.length;
  return room - penFor(field).measureText(words).width - spacing;
}

/** Settings' side column at its narrowest (#2919 D18): `clamp(180px, …)` in `App.css`. */
const NARROWEST_SIDE = 180;

/** Whether the tabs are docked on the panel in the cell's theme (Purlis), not on a strip of
 *  their own (Purlis Classic): only then does the chosen tab join what is under it. */
function docked(canvas: HTMLElement): boolean {
  const layout = canvas.querySelector('[data-scope="tabs"][data-part="layout"]');
  return (
    layout !== null && getComputedStyle(layout).getPropertyValue("--tabs-joined").trim() === "1"
  );
}

/** Whether `el` paints a fill of its own: a fill other than an element's with none. */
function filled(el: Element): boolean {
  const probe = document.createElement("div");
  document.body.append(probe);
  const none = getComputedStyle(probe).backgroundColor;
  probe.remove();
  return getComputedStyle(el).backgroundColor !== none;
}

/**
 * **What every view tab is held to** (#3147):
 *
 * - the view says its tab's name nowhere, as a heading or as words of its own;
 * - the content panel is the chosen tab's panel, named by it;
 * - nothing between the view's top and its body has a fill of its own (a file's toolbar is the
 *   file tab's own ground, R146), and where the tabs are docked the chosen tab joins the view on
 *   its fill, its bottom on the pane's top;
 * - the pane's actions are the chat pane's cluster in the chat pane's place, the pane's top
 *   right, and nothing in the view's first row is under them.
 */
async function oneWithItsTab(canvasElement: HTMLElement, title: string) {
  const canvas = within(canvasElement);
  const tab = canvas.getByRole("tab", { name: title });
  const panel = canvas.getByRole("tabpanel");
  expect(panel).toHaveAttribute("aria-labelledby", tab.id);
  expect(panel).toHaveAccessibleName(title);

  const frame = canvasElement.querySelector('[data-testid="view frame"]') as HTMLElement;
  const view = frame.querySelector(".view-pane") as HTMLElement;
  // No title: no heading names it, and nothing says it as words of its own.
  expect(within(view).queryByRole("heading", { name: title })).toBeNull();
  expect(within(view).queryByText(title, { exact: true })).toBeNull();

  // No band: the view's first row, and everything between the pane's top and the body, draws
  // on the fill under it; a file's toolbar is its tab's own ground.
  const first = view.querySelector(".view-head");
  const toolbar = view.querySelector(".piece-files-head");
  if (first !== null) expect(filled(first)).toBe(false);
  expect(filled(view)).toBe(false);
  const ground = toolbar ?? (frame.querySelector(".pane.view") as HTMLElement);
  if (docked(canvasElement)) {
    const cell = tab.closest('[data-part="tab"]') as Element;
    expect(boxOf(cell).bottom).toBeCloseTo(boxOf(frame).top, 0);
    expect(getComputedStyle(cell).backgroundColor).toBe(getComputedStyle(ground).backgroundColor);
  }

  // The actions, drawn as the keyboard reaches them: the chat pane's cluster, at the pane's top
  // right, and clear of everything the first row holds.
  const split = canvas.getByRole("button", { name: "Split right" });
  split.focus();
  await waitFor(() => expect(split).toBeVisible());
  const actions = frame.querySelector(".pane-head > .pane-actions") as HTMLElement;
  expect(actions).not.toBeNull();
  const at = boxOf(actions);
  expect(boxOf(frame).right - at.right).toBeLessThanOrEqual(16);
  expect(at.top - boxOf(frame).top).toBeLessThanOrEqual(16);
  const row = first ?? toolbar ?? view.querySelector(".ui-settings-top");
  for (const one of row?.querySelectorAll("button, [role='radio'], .view-head-says, code") ?? []) {
    const box = boxOf(one);
    if (box.top < at.bottom && box.bottom > at.top) expect(box.right).toBeLessThanOrEqual(at.left);
  }
  expect(
    within(actions)
      .getAllByRole("button")
      .map((one) => one.getAttribute("aria-label")),
  ).toEqual(["Split right", "Split down", "Close this view"]);
}

/** What can be pressed in the view and is drawn under the pane's actions, by its words: it is
 *  looked for with the actions put out of the way, at the middle of where the two meet. */
function pressableUnderTheActions(canvasElement: HTMLElement): string[] {
  const frame = canvasElement.querySelector('[data-testid="view frame"]') as HTMLElement;
  const head = frame.querySelector(":scope > .pane-head") as HTMLElement;
  const at = boxOf(head.querySelector(".pane-actions"));
  const under: string[] = [];
  head.style.visibility = "hidden";
  try {
    // An element whose `tabindex` is -1 is focused by a script alone (a page's heading, #10000):
    // no press and no Tab reaches it, so it may lie under the actions.
    const pressable = frame.querySelectorAll<HTMLElement>(
      ".view-pane :is(button, a[href], input, select, textarea, [role='radio'], [tabindex]:not([tabindex='-1']))",
    );
    for (const one of pressable) {
      const box = boxOf(one);
      const left = Math.max(box.left, at.left);
      const right = Math.min(box.right, at.right);
      const top = Math.max(box.top, at.top);
      const bottom = Math.min(box.bottom, at.bottom);
      if (right - left < 1 || bottom - top < 1) continue;
      const hit = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
      if (hit !== null && one.contains(hit))
        under.push(one.textContent?.trim() || one.tagName.toLowerCase());
    }
  } finally {
    head.style.visibility = "";
  }
  return under;
}

/**
 * **Nothing pressable under the actions, a frame at a time** (#10120's hang): asked again on each
 * frame until it holds or `UNDER_THE_ACTIONS_MS` runs out, then failed with what is under them.
 * Never inside `waitFor`: the check hides the pane's head and shows it again, `waitFor` runs it
 * again on every change in the document, so a check that fails would run in one task for ever,
 * the page would stop, and the shard would hang with nothing said (`expectDrawnWhole`'s note).
 */
async function untilNothingUnderTheActions(canvasElement: HTMLElement, scrolledTo: number) {
  const until = performance.now() + UNDER_THE_ACTIONS_MS;
  let under = pressableUnderTheActions(canvasElement);
  while (under.length > 0 && performance.now() < until) {
    await new Promise((frame) => requestAnimationFrame(frame));
    under = pressableUnderTheActions(canvasElement);
  }
  expect(under, `pressable under the pane's actions, scrolled to ${scrolledTo}`).toEqual([]);
}

/** How long the view may take to draw where it was scrolled to. */
const UNDER_THE_ACTIONS_MS = 3_000;

/**
 * **Nothing that can be pressed passes under the pane's actions as the view scrolls** (#3147):
 * at rest, part of the way down and at the end, a press where the actions are is always one of
 * theirs. A view that scrolls is held to scroll here.
 */
async function nothingScrollsUnderTheActions(canvasElement: HTMLElement) {
  // Settings' page rows scroll under its header, beside its side column (#2919, R37).
  const scrollers = [
    ...canvasElement.querySelectorAll<HTMLElement>(".view-body, .view-body pre, .ui-setting-rows"),
  ];
  const scroller = scrollers.find((one) => one.scrollHeight > one.clientHeight + 1);
  // Says what was measured when nothing scrolls, so a story whose view stopped scrolling says so.
  expect(
    scroller === undefined
      ? scrollers.map((one) => `${one.className}: ${one.scrollHeight}/${one.clientHeight}`)
      : [],
  ).toEqual([]);
  const end = (scroller as HTMLElement).scrollHeight;
  for (const to of [0, 24, 61, 140, end]) {
    (scroller as HTMLElement).scrollTop = to;
    await untilNothingUnderTheActions(canvasElement, to);
  }
  expect((scroller as HTMLElement).scrollTop).toBeGreaterThan(0);
  (scroller as HTMLElement).scrollTop = 0;
}

/** **The room the view's first row keeps at its start and at its end** (#5442), in pixels. */
function firstRowRoom(canvasElement: HTMLElement): { start: number; end: number } {
  const first = canvasElement.querySelector(".view-head") as HTMLElement;
  const { paddingInlineStart, paddingInlineEnd } = getComputedStyle(first);
  return { start: parseFloat(paddingInlineStart), end: parseFloat(paddingInlineEnd) };
}

/** Puts the keyboard down, so the picture shows the view at rest. */
const atRest = () => (document.activeElement as HTMLElement | null)?.blur();

/**
 * **Settings**: its levels are its first row, at the pane's top, the pane's actions at the
 * row's end; no "Settings" above them. They stay at the top as its body scrolls, on the view's
 * own fill, so nothing passes under the actions. The keyboard goes from the actions to the
 * levels.
 */
export const Settings: Story = {
  args: { shown: "settings" },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await oneWithItsTab(canvasElement, "Settings");
    const project = canvas.getByRole("radio", { name: "Project" });
    // The levels share the actions' row.
    const actions = boxOf(canvasElement.querySelector(".pane-actions"));
    expect(boxOf(project).top).toBeLessThan(actions.bottom);
    await nothingScrollsUnderTheActions(canvasElement);
    // **The search's words are whole in the narrowest column** (#6378): its placeholder fits
    // the box's room for text, in every pictured theme. The box spans the column, so it loses
    // what the column would lose at its floor; the words are measured once the fonts are in.
    await document.fonts.ready;
    const search = canvas.getByRole<HTMLInputElement>("searchbox", { name: "Search settings" });
    expect(search.placeholder).not.toBe("");
    const side = boxOf(canvasElement.querySelector(".ui-settings-side")).width;
    expect(side).toBeGreaterThanOrEqual(NARROWEST_SIDE);
    expect(spareRoom(search, search.placeholder) - (side - NARROWEST_SIDE)).toBeGreaterThanOrEqual(
      0,
    );
    canvas.getByRole("button", { name: "Close this view" }).focus();
    await userEvent.tab();
    await untilFocused(() => project, "Tab reaches the project");
    expectFocusInSight();
    atRest();
  },
};

/**
 * **A view alone in its tab** (#5318): no splits and no close over its content. Its splits are in
 * the palette and on its tab's menu, and its tab's × closes it. Its first row takes the whole
 * width (#5442): in the narrow pane `Narrow` draws with its controls, it needs no second line.
 */
export const AloneInItsTab: Story = {
  args: { shown: "persona", alone: true, width: 400 },
  play: async ({ canvas, canvasElement }) => {
    await canvas.findByRole("tabpanel");
    expect(canvasElement.querySelector(".pane-actions")).toBeNull();
    expect(canvas.queryByRole("button", { name: /^Split |^Close this view$/ })).toBeNull();
    // **Its first row takes the pane's whole width** (#5442): it keeps no room for controls it
    // does not draw, so it ends as far in from the pane's end as it starts from its start.
    const { start, end } = firstRowRoom(canvasElement);
    expect(end).toBe(start);
  },
};

/**
 * **Settings with the pane's actions drawn**, the chat pane's cluster at the top right, at the end
 * of the levels' row and over nothing.
 */
export const SettingsActionsShown: Story = {
  args: { shown: "settings" },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await oneWithItsTab(canvasElement, "Settings");
    expect(pressableUnderTheActions(canvasElement)).toEqual([]);
    // The keyboard on the first of them; Esc puts its tooltip away, so the picture shows the
    // actions in place and nothing over them.
    const split = canvas.getByRole("button", { name: "Split right" });
    split.focus();
    await waitFor(() => expect(split).toBeVisible());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(within(document.body).queryByRole("tooltip")).toBeNull());
    expect(split).toHaveFocus();
    expectFocusInSight();
  },
};

/**
 * **A vault**: what kind of vault it is and how much it holds stay as quiet words in its first
 * row, beside Delete vault…; its name is its tab's alone.
 */
export const Vault: Story = {
  args: { shown: "vault" },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await oneWithItsTab(canvasElement, "forge");
    await nothingScrollsUnderTheActions(canvasElement);
    canvas.getByRole("button", { name: "Close this view" }).focus();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Delete vault…" }),
      "Tab reaches Delete vault…",
    );
    expectFocusInSight();
    atRest();
  },
};

/** **A persona**: its own rows on its first row, no name or mark above them. */
export const Persona: Story = {
  args: { shown: "persona" },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await oneWithItsTab(canvasElement, "steward");
    await nothingScrollsUnderTheActions(canvasElement);
    // Not alone, its first row keeps the room its pane's controls take at its end (#5442).
    const { start, end } = firstRowRoom(canvasElement);
    const actions = boxOf(canvasElement.querySelector(".pane-head > .pane-actions"));
    expect(end).toBeGreaterThanOrEqual(actions.width + start);
    canvas.getByRole("button", { name: "Close this view" }).focus();
    for (const name of ["Edit persona.md", "Profile…", "Delete persona…"]) {
      await userEvent.tab();
      await untilFocused(() => canvas.getByRole("button", { name }), `Tab reaches ${name}`);
      expectFocusInSight();
    }
    atRest();
  },
};

/** **The shared memory**: its `+` and its archive on its first row, the list under them. */
export const Memory: Story = {
  args: { shown: "memory" },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await oneWithItsTab(canvasElement, "Shared memory");
    await nothingScrollsUnderTheActions(canvasElement);
    canvas.getByRole("button", { name: "Close this view" }).focus();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "New shared memory" }),
      "Tab reaches New shared memory",
    );
    expectFocusInSight();
    atRest();
  },
};

/**
 * **A file's own tab**: its toolbar is its first row, with no empty row above it, and says the
 * file's path alone, quiet: the tab is its name (R146, #3147).
 */
export const File: Story = {
  args: { shown: "file" },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await oneWithItsTab(canvasElement, "purlis.toml");
    const frame = canvasElement.querySelector('[data-testid="view frame"]') as HTMLElement;
    const toolbar = frame.querySelector(".piece-files-head") as HTMLElement;
    expect(frame.querySelector(".view-head")).toBeNull();
    expect(boxOf(toolbar).top - boxOf(frame).top).toBeLessThanOrEqual(1);
    await nothingScrollsUnderTheActions(canvasElement);
    canvas.getByRole("button", { name: "Close this view" }).focus();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open in your editor" }),
      "Tab reaches Open in your editor",
    );
    expectFocusInSight();
    atRest();
  },
};

/** **A narrow pane**: the persona's first row wraps under the actions' room, never under them. */
export const Narrow: Story = {
  args: { shown: "persona", width: 400 },
  play: async ({ canvasElement }) => {
    await oneWithItsTab(canvasElement, "steward");
    await nothingScrollsUnderTheActions(canvasElement);
    atRest();
  },
};
