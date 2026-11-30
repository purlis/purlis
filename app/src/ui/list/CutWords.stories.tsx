// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A name cut at whole words** (#8116; design D8.8, UI.2, C81): a whole name, a cut name in
 * three boxes, a first word wider than its box, a row's parts giving way at three widths, and a
 * sidebar's 168 folders at 300 px, in the real font. The two engines measure the font
 * differently, so a play holds the property, never a string or a pixel: each drawn name is the
 * whole name or whole words of it then "…", never ending on trimmed punctuation, and it fits its
 * box as the stories' pen measures it. Walked by the keyboard, held to axe and compared with its
 * baseline in Chromium and WebKit (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { agoSaid } from "../../ages";
import { useNow } from "../../rowClock";
import {
  atTwiceTheText,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  penFor,
  pinnedNow,
  tabInto,
  untilFocused,
} from "../../stories.testkit";
import { Panel } from "../panel/Panel";
import { CutRoom, CutWords, useCutRoom } from "./CutWords";
import { List, ListRow } from "./List";
import { RowLabel, RowTrail } from "./Row";
import { ELLIPSIS, giveWay } from "./wordCut";

// The rows below are this file's own data (spec R-569): copied, never imported from a prototype.

/** **The narrowed list's very long branch**, as words (#7998's `AVeryLongBranchName`). */
const LONG =
  "when a person clicks a branch in the repos view the sidebar file list opens narrowed to that branch folder and says so";

/** A first word no box of a sidebar holds. */
const ONE_LONG_WORD = "Supercalifragilisticexpialidocious-and-then-some is one word";

/** The Repos view prototype's titles (#7997), the long ones among them. */
const TITLES = [
  "The in-app chat path is deleted: chats run only in the session host",
  "Forget always names the machine that keeps the runner",
  "H20: the new-chat picker reads the project's policy once, not per persona",
  "Kept task screens: kept at a quit, a Settings switch, and the number's size",
  "Secret ask: the end-to-end check and final security review",
  "Runners: where a carried sign-in waits, and which runners carry",
  "SC-4: Hibernate greyed on a runner's chat, with the core's reason",
  "Fault suite: Pool forgotten and B1–B4 run in the app's remote-pool behaviour tests",
  "NO-3 follow-ups: Start fresh keeps its place and warns mid-turn; focus after Forget",
  "Pool setup says a pool's host needs Linux 6.12 before a chat is tried",
  "Card family: a pressable card member for the welcome's doors and repo cards",
  "Guard, a path is no program",
  "Theme specimen — dark contrast floors",
  "Settings; the proxy page",
  "Closed-PR list per repo, ETag-conditional",
  "Chat pane band rows",
  LONG,
];

/** **168 folders in two repos**, 253 GB in all: a sidebar's Repos list as phase 0 knows it. */
const FOLDERS = Array.from({ length: 168 }, (_, i) => ({
  id: `folder-${i}`,
  repo: i % 4 === 0 ? "site" : "purlis",
  name: TITLES[i % TITLES.length],
  // 167 rows of 1.5 GB and the last of 2.5 GB: 253 GB.
  size: i === 167 ? "2.5 GB" : "1.5 GB",
}));

/** What a cut never ends on before its "…". */
/** The punctuation trimmed: Latin, the dashes, CJK and fullwidth, and "…" itself. */
const PUNCTUATION = ",;:.–—、。，；：！？…";
const TRIMMED = new RegExp(`[${PUNCTUATION}\\s]$`, "u");
const TRAILING_PUNCTUATION = new RegExp(`[${PUNCTUATION}]+$`, "u");

/**
 * **Each drawn name inside `inside` is cut at a word, and fits its box in the real font**:
 * the whole name, its first word alone, or whole words of it then "…" with no trimmed
 * punctuation before it. Measured with the stories' pen, in the font each name is drawn in.
 */
function expectCutAtWords(inside: HTMLElement, step: string): void {
  const faults: string[] = [];
  const names = inside.querySelectorAll<HTMLElement>('[data-part="cut-words"]');
  if (names.length === 0) throw new Error(`${step}: no name is drawn`);
  for (const name of names) {
    const whole = name.querySelector(".sr-only")?.textContent ?? "";
    const shown = name.querySelector<HTMLElement>('[aria-hidden="true"]');
    const drawn = shown?.textContent ?? "";
    const words = whole.split(" ");
    const clipped = name.dataset.clipped !== undefined;
    // Whatever is drawn fits its box, but a first word wider than the box, clipped at its edge.
    if (shown !== null && !clipped) {
      const width = penFor(shown).measureText(drawn).width;
      // Half a pixel is a rounding, not a cut (`drawnCut.ts`).
      if (width > name.clientWidth + 0.5)
        faults.push(`"${drawn}" takes ${width.toFixed(1)} px of ${name.clientWidth}`);
    }
    if (drawn === whole) continue;
    // A first word alone: wider than its box and clipped, or with no room for its "…".
    if (drawn === words[0]) {
      if (name.dataset.cut === undefined) faults.push(`"${drawn}" is cut but not said to be`);
      continue;
    }
    if (clipped) {
      faults.push(`"${drawn}" is clipped but is not "${words[0]}"`);
      continue;
    }
    if (!drawn.endsWith(ELLIPSIS)) {
      faults.push(`"${drawn}" is cut with no "…"`);
      continue;
    }
    const kept = drawn.slice(0, -ELLIPSIS.length);
    if (TRIMMED.test(kept)) faults.push(`"${drawn}" ends on punctuation`);
    const keptWords = kept.split(" ");
    const last = keptWords.length - 1;
    const atWords = keptWords.every((word, i) =>
      i < last ? word === words[i] : words[i]?.replace(TRAILING_PUNCTUATION, "") === word,
    );
    if (!atWords) faults.push(`"${drawn}" ends inside a word of "${whole}"`);
  }
  if (faults.length > 0) throw new Error(`${step}: ${faults.join("; ")}`);
}

/** **Every name in `inside` is drawn to its room**: its list's width and font are known. A room
 *  hears its width from its observer a frame after it is drawn. */
async function untilFitted(inside: HTMLElement): Promise<void> {
  await waitFor(
    () => {
      const names = [...inside.querySelectorAll<HTMLElement>('[data-part="cut-words"]')];
      expect(names.length).toBeGreaterThan(0);
      expect(names.filter((one) => one.dataset.fitted === undefined)).toEqual([]);
    },
    { timeout: 3_000 },
  );
}

/** **A geometry token in px**, as the theme resolves it now: the computed length of a padding
 *  set to it, on an element no layout is asked of. */
function tokenPx(token: string): number {
  const probe = document.createElement("span");
  probe.style.paddingInlineStart = `var(${token})`;
  document.body.append(probe);
  const px = parseFloat(getComputedStyle(probe).paddingInlineStart);
  probe.remove();
  return px;
}

/**
 * **What a dense list's row takes from its list's width around its parts**, in px: the list
 * body's own padding (`--space-2`) and the dense row's (`--space-3`) at each end, and the row's
 * gap between parts (`--space-3`), read from the tokens `list.css` draws them with.
 */
function denseRowInset(): { inset: number; gap: number } {
  const body = tokenPx("--space-2");
  const row = tokenPx("--space-3");
  return { inset: 2 * body + 2 * row, gap: row };
}

/** A name in a box `width` px wide, on its own. */
function NameInABox({ text, width }: { text: string; width: number }) {
  return (
    <div style={{ inlineSize: `${width}px` }}>
      <CutRoom>
        <CutWords text={text} less={0} />
      </CutRoom>
    </div>
  );
}

const meta = {
  component: NameInABox,
  args: { text: "Chat pane band rows", width: 276 },
} satisfies Meta<typeof NameInABox>;
export default meta;
type Story = StoryObj<typeof meta>;

/** **A name that fits is drawn whole.** */
export const AWholeName: Story = {
  play: async ({ canvasElement }) => {
    await untilFitted(canvasElement);
    const name = canvasElement.querySelector<HTMLElement>('[data-part="cut-words"]');
    await expect(name?.dataset.cut).toBeUndefined();
    await expect(
      within(canvasElement).getByText("Chat pane band rows", { selector: "[aria-hidden]" }),
    ).toBeVisible();
    expectCutAtWords(canvasElement, "a whole name");
  },
};

/** **The very long branch in boxes of 120, 200 and 276 px**: as many whole words as fit, then
 *  "…", the whole name heard. */
export const ACutNameInThreeBoxes: Story = {
  render: () => (
    <div style={{ display: "grid", gap: "var(--space-4)" }}>
      {[120, 200, 276].map((width) => (
        <NameInABox key={width} text={LONG} width={width} />
      ))}
    </div>
  ),
  play: async ({ canvasElement }) => {
    // a_cut_name_ends_at_a_word_in_the_real_font (R-338, R-592)
    await untilFitted(canvasElement);
    const names = canvasElement.querySelectorAll<HTMLElement>('[data-part="cut-words"]');
    await expect(names).toHaveLength(3);
    for (const name of names) {
      await expect(name.dataset.cut, "the long name is cut in every box").toBe("true");
      // Heard whole: the drawn words are hidden from the reader, the whole name is not.
      await expect(name.querySelector(".sr-only")).toHaveTextContent(LONG);
      await expect(name.querySelector('[aria-hidden="true"]')?.textContent).not.toBe(LONG);
    }
    expectCutAtWords(canvasElement, "the long name in three boxes");
  },
};

/** **A first word wider than its box** is drawn whole and clipped at the box's edge, with no
 *  "…"; its reader hears it whole. */
export const AFirstWordWiderThanItsBox: Story = {
  args: { text: ONE_LONG_WORD, width: 120 },
  play: async ({ canvasElement }) => {
    await untilFitted(canvasElement);
    const name = canvasElement.querySelector<HTMLElement>('[data-part="cut-words"]');
    await expect(name?.dataset.clipped).toBe("true");
    const drawn = name?.querySelector('[aria-hidden="true"]')?.textContent ?? "";
    await expect(drawn).toBe("Supercalifragilisticexpialidocious-and-then-some");
    await expect(drawn.includes(ELLIPSIS)).toBe(false);
    await expect(getComputedStyle(name as Element).textOverflow).toBe("clip");
    expectCutAtWords(canvasElement, "a first word wider than its box");
  },
};

/** The now the rows' ages are read against. */
const NOW = "2026-11-28T12:00:00Z";

/** A finished folder's row, as phase 2's U1 will lay it out: its parts given way in C81's order. */
function GivenRow({ stamped }: { stamped: string }) {
  const room = useCutRoom();
  const nowMs = useNow();
  const age = agoSaid(Math.floor((nowMs - Date.parse(stamped)) / 1000), new Date(nowMs));
  const { inset, gap } = denseRowInset();
  const given = giveWay(
    {
      name: "Guard, a path is no program at all",
      number: "#42",
      trail: ["3 behind", "dormant in 4d"],
      tag: "site",
      age,
      size: "4.1 GB",
      gap,
    },
    Math.max(0, room.width - inset),
    room.measure,
    room.font,
  );
  const parts = [given.number, ...given.trail, given.tag, given.age, given.size];
  return (
    <ListRow id="guard" textValue="Guard, a path is no program at all">
      <RowLabel>
        <CutWords text="Guard, a path is no program at all" less={room.width - given.nameRoom} />
      </RowLabel>
      {parts
        .filter((one): one is string => one !== undefined)
        .map((one) => (
          <RowTrail key={one}>{one}</RowTrail>
        ))}
    </ListRow>
  );
}

/**
 * **A row's parts giving way at 720, 340 and 200 px** (R-503): the trail's words go first, then
 * the repo tag, then the age, then the name, down to its first whole word and "…"; the pull
 * request's number and the size stay at every width. The ages read a pinned now.
 */
export const GivingWayAtThreeWidths: Story = {
  decorators: [pinnedNow(NOW)],
  render: () => (
    <div style={{ display: "grid", gap: "var(--space-4)" }}>
      {[720, 340, 200].map((width) => (
        <div key={width} style={{ inlineSize: `${width}px` }}>
          <CutRoom>
            <List aria-label={`A row at ${width} px`} size="sm">
              <GivenRow stamped="2026-11-26T12:00:00Z" />
            </List>
          </CutRoom>
        </div>
      ))}
    </div>
  ),
  play: async ({ canvasElement, userEvent }) => {
    await untilFitted(canvasElement);
    const story = within(canvasElement);
    const [wide, middle, narrow] = story.getAllByRole("grid");
    for (const list of [wide, middle, narrow]) {
      await expect(within(list).getByText("#42")).toBeVisible();
      await expect(within(list).getByText("4.1 GB")).toBeVisible();
    }
    const said = (list: HTMLElement) => list.textContent ?? "";
    // The trail's words go before the tag, the tag before the age.
    await expect(said(wide)).toContain("dormant in 4d");
    for (const list of [middle, narrow]) {
      const text = said(list);
      if (text.includes("site")) await expect(text).not.toContain("dormant in 4d");
      if (!text.includes("2 days ago")) await expect(text).not.toContain("site");
    }
    await expect(said(narrow)).not.toContain("3 behind");
    expectCutAtWords(canvasElement, "giving way");
    // The keyboard walks each list's one row.
    await tabInto(() => wide);
    const row = within(wide).getByRole("row");
    await untilFocused(() => row, "giving way: Tab reaches the widest row");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(() => within(middle).getByRole("row"), "giving way: Tab reaches the next");
    expectFocusInSight();
  },
};

/** **A sidebar's Repos list**: 168 folders in two repos, each name cut to what the row's repo
 *  tag and size leave it. */
function SidebarFolders() {
  return (
    <Panel variant="side">
      <div style={{ inlineSize: "300px", blockSize: "480px", overflow: "auto" }}>
        <CutRoom>
          <List aria-label="Folders" size="sm">
            {FOLDERS.map((folder) => (
              <SidebarRow key={folder.id} {...folder} />
            ))}
          </List>
        </CutRoom>
      </div>
    </Panel>
  );
}

/** One folder's row in the sidebar: its name, and its size and repo tag at the end. */
function SidebarRow({
  id,
  repo,
  name,
  size,
}: {
  id: string;
  repo: string;
  name: string;
  size: string;
}) {
  const room = useCutRoom();
  const { inset, gap } = denseRowInset();
  const tag = repo === "purlis" ? undefined : repo;
  const given = giveWay(
    { name, trail: [], tag, size, gap },
    Math.max(0, room.width - inset),
    room.measure,
    room.font,
  );
  return (
    <ListRow id={id} textValue={name}>
      <RowLabel>
        <CutWords text={name} less={room.width - given.nameRoom} />
      </RowLabel>
      {given.tag !== undefined && <RowTrail>{given.tag}</RowTrail>}
      <RowTrail>{given.size}</RowTrail>
    </ListRow>
  );
}

/** **168 folders at the sidebar's 300 px** (R-592's play half): no name ends inside a word or on
 *  punctuation, in either engine's font. */
export const ASidebarOf168Folders: Story = {
  render: () => <SidebarFolders />,
  play: async ({ canvasElement }) => {
    // no_name_ends_inside_a_word_or_on_punctuation (R-592)
    await untilFitted(canvasElement);
    const list = within(canvasElement).getByRole("grid", { name: "Folders" });
    await expect(within(list).getAllByRole("row")).toHaveLength(168);
    expectCutAtWords(canvasElement, "168 folders at 300 px");
    // Sidebar names keep more than their first word or three (bug 13): at 300 px, at least
    // half the rows draw four words or more.
    const kept = [...canvasElement.querySelectorAll('[data-part="cut-words"] [aria-hidden]')].map(
      (one) => (one.textContent ?? "").split(" ").length,
    );
    const keepingFour = kept.filter((words) => words > 3).length;
    await expect(
      keepingFour / kept.length,
      "rows that keep four words or more",
    ).toBeGreaterThanOrEqual(0.5);
    await tabInto(() => list);
    const first = within(list).getAllByRole("row")[0];
    await untilFocused(() => first, "168 folders: Tab reaches the first row");
    expectFocusInSight();
  },
};

/** **The cut at twice the text** (R-464's stand-in): the font doubles, the cut moves with it,
 *  and nothing scrolls sideways or lies over another row. */
export const AtTwiceTheText: Story = {
  decorators: [atTwiceTheText],
  render: () => <SidebarFolders />,
  play: async ({ canvasElement }) => {
    await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
    await untilFitted(canvasElement);
    const list = within(canvasElement).getByRole("grid", { name: "Folders" });
    expectCutAtWords(canvasElement, "at twice the text");
    expectReadableAtTwiceTheText(within(list).getAllByRole("row").slice(0, 12));
  },
};
