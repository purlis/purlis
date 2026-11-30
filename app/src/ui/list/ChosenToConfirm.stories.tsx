// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Phase 0's window parts together** (K0, #8126, map #7990): the one place phase 0 uses its four
 * list parts at once, as phase 2's U tickets will for real. A `List` of 168 typed folders in two
 * repos, each repo a `ListFoldSection` whose line sticks (L3), each name cut at whole words (L2),
 * a choice made with ⌘-click and ⇧-click (L1), and a `ConfirmList` (L4) of the chosen folders,
 * opened by Enter on the focused row. The rows are `cutWords.testkit`'s, typed data built for
 * the effort's tests (spec R-569), never a prototype's file. Held to axe and compared with its
 * baseline in Chromium and WebKit (`docs/component-stories.md`); the dialog's picture is the page.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useRef, useState, type CSSProperties } from "react";
import type { Selection } from "react-aria-components";
import { expect, waitFor, within } from "storybook/test";
import { onAMac } from "../../mac";
import { drawnCut } from "../drawnCut";
import { expectDrawnWhole, pictureNow, untilFocused, untilSettled } from "../../stories.testkit";
import { ConfirmList } from "../dialog/ConfirmList";
import { focusLandsOnANamedElement } from "../dialog/closed.testkit";
import type { Going } from "../dialog/confirmWords";
import { Panel } from "../panel/Panel";
import { CutRoom, CutWords, useCutRoom } from "./CutWords";
import { denseRowInset, expectCutAtWords, untilFitted } from "./cutAtWords.testkit";
import { ROWS, type CutRow } from "./cutWords.testkit";
import { ListFoldSection } from "./Fold";
import { List, ListRow, listScroller } from "./List";
import { RowLabel, RowTrail } from "./Row";
import { giveWay } from "./wordCut";

/** The stand-in pinned block's height, the caller's to give the list (L3's `listScroller`). */
const PINNED_SIZE = "calc(var(--size-control) * 2)";

/** The two repos, in the view's order, each a fold of its folders. */
const REPOS = ["purlis", "site"] as const;
const inRepo = (repo: CutRow["repo"]) => ROWS.filter((row) => row.repo === repo);

/** When every size was measured: none is stale. */
const MEASURED_AT = Date.parse("2026-11-29T12:00:00Z") / 1000;

/** A chosen folder as the confirm list takes it: it goes, its branch kept, its size known. */
const going = (row: CutRow): Going => ({
  id: row.id,
  name: row.name,
  repo: row.repo,
  branch: "kept",
  size: { state: "known", total: row.tenths * 1e8, measured_at: MEASURED_AT, stale: false },
});

/** What a dense row takes around its parts (`denseRowInset`), read once for the whole list. */
type Around = ReturnType<typeof denseRowInset>;

/** **One folder's row**: its name cut to what its size leaves it, in C81's giving-way order. */
function FolderRow({ row, around }: { row: CutRow; around: Around }) {
  const room = useCutRoom();
  const { inset, gap } = around;
  const given = giveWay(
    { name: row.name, trail: [], size: `${(row.tenths / 10).toFixed(1)} GB`, gap },
    Math.max(0, room.width - inset),
    room.measure,
    room.font,
  );
  return (
    <ListRow id={row.id} textValue={row.name}>
      <RowLabel>
        <CutWords text={row.name} less={room.width - given.nameRoom} />
      </RowLabel>
      <RowTrail>{given.size}</RowTrail>
    </ListRow>
  );
}

/**
 * **The list of folders, by repo**, inside its `CutRoom`. What a dense row takes around its parts
 * is read here, once each time the list is drawn, never by each row: reading it puts a probe in
 * the page and asks for its style, and 168 rows asking on every render cost WebKit seconds of
 * style work on each draw, past the story's budget (#8468).
 */
function Folders({
  chosen,
  onChosen,
  onOpen,
}: {
  chosen: Selection;
  onChosen: (chosen: Selection) => void;
  onOpen: () => void;
}) {
  const around = denseRowInset();
  return (
    <List
      aria-label="Folders"
      size="sm"
      selectionMode="multiple"
      selectionBehavior="toggle"
      selectedKeys={chosen}
      onSelectionChange={onChosen}
      onAction={onOpen}
    >
      {REPOS.map((repo) => (
        <ListFoldSection key={repo} id={repo} title={repo} count={inRepo(repo).length} named>
          {inRepo(repo).map((row) => (
            <FolderRow key={row.id} row={row} around={around} />
          ))}
        </ListFoldSection>
      ))}
    </List>
  );
}

/**
 * **168 folders in two repos under a pinned block**, in a side panel, chosen by toggle: a
 * ⌘-click or ⇧-click chooses, Enter on a row opens the confirm list of what is chosen. Closed,
 * it says how, under the list.
 */
function ChosenToConfirm() {
  const [chosen, setChosen] = useState<Selection>(new Set());
  const [asking, setAsking] = useState<readonly Going[] | null>(null);
  const [said, setSaid] = useState("Nothing asked");
  const scroller = useRef<HTMLDivElement>(null);
  const open = () => {
    const ids = chosen === "all" ? new Set(ROWS.map((row) => row.id)) : chosen;
    setAsking(ROWS.filter((row) => ids.has(row.id)).map(going));
  };
  const bytes = (asking ?? []).reduce(
    (sum, one) => sum + (one.size.state === "known" ? one.size.total : 0),
    0,
  );
  return (
    <div style={{ display: "grid", gap: "var(--space-3)", justifyItems: "start" }}>
      <Panel variant="side">
        <div
          {...listScroller()}
          ref={scroller}
          data-testid="scroller"
          style={
            {
              inlineSize: "30rem",
              blockSize: "26rem",
              "--list-pinned-size": PINNED_SIZE,
              "--list-bar-size": "0px",
            } as CSSProperties
          }
        >
          <div
            data-testid="pinned"
            style={{
              position: "sticky",
              insetBlockStart: 0,
              zIndex: 2,
              blockSize: PINNED_SIZE,
              backgroundColor: "var(--surface-base)",
            }}
          >
            <p style={{ margin: 0 }}>253 GB in 168 folders</p>
          </div>
          <CutRoom>
            <Folders chosen={chosen} onChosen={setChosen} onOpen={open} />
          </CutRoom>
        </div>
        {asking !== null && (
          <ConfirmList
            title="Put folders away?"
            description="Their branches are kept."
            act="Put away"
            goes={asking}
            stays={[]}
            bytes={bytes}
            unmeasured={0}
            onAct={async () => {
              setSaid("Put away");
              setAsking(null);
            }}
            onClose={() => {
              setSaid("Cancelled");
              setAsking(null);
            }}
            returnTo={[() => scroller.current?.querySelector('[role="grid"]') ?? null]}
          />
        )}
      </Panel>
      <p data-testid="said" style={{ margin: 0 }}>
        {said}
      </p>
    </div>
  );
}

const meta = {
  component: ChosenToConfirm,
} satisfies Meta<typeof ChosenToConfirm>;
export default meta;
type Story = StoryObj<typeof meta>;

const boxOf = (element: Element) => element.getBoundingClientRect();

/** Whether two boxes share any area: touching edges do not, nor do they within half a pixel. */
const intersect = (one: DOMRect, other: DOMRect) =>
  one.top < other.bottom - 0.5 &&
  other.top < one.bottom - 0.5 &&
  one.left < other.right - 0.5 &&
  other.left < one.right - 0.5;

/** Waits for the scroll just made to be drawn. */
const drawn = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** ⌘ on a Mac, Ctrl elsewhere: the key that toggles a row. */
const COMMAND = () => (onAMac() ? "Meta" : "Control");

/**
 * **Every name the confirm list draws ends at a word** (D8.8, C81): a name that does not fit its
 * row is cut by the word cut (`CutWords`), at whole words then "…", and never by the stylesheet's
 * ellipsis, which ends inside a word.
 */
function expectTheListsNamesEndAtAWord(dialog: HTMLElement, step: string): void {
  const labels = [
    ...dialog.querySelectorAll<HTMLElement>('[data-confirm-item] [data-part="label"]'),
  ];
  if (labels.length === 0) throw new Error(`${step}: the confirm list draws no name`);
  const faults = labels
    .filter((label) => label.querySelector('[data-part="cut-words"]') === null && drawnCut(label))
    .map((label) => `"${label.textContent ?? ""}" is cut by the stylesheet, inside a word`);
  if (faults.length > 0) throw new Error(`${step}: ${faults.join("; ")}`);
  if (dialog.querySelector('[data-part="cut-words"]') !== null) expectCutAtWords(dialog, step);
}

/**
 * **A confirm list of chosen cut names opens above the sticky line and gives focus back**
 * (K0, L1-L4 together): scrolled until purlis's line sticks under the pinned block, every name
 * in sight cut at a word; a ⌘-click chooses one folder and a ⇧-click the range to another, the
 * very long branch among them; Enter on the focused row opens the confirm list of the chosen
 * folders, drawn whole over the stuck line, its names ending at words; Esc closes it, and the
 * keyboard is back on the row that opened it, by its name. The picture is the page, the confirm
 * list over the list.
 */
export const a_confirm_list_of_chosen_cut_names_opens_above_the_sticky_line_and_gives_focus_back: Story =
  {
    parameters: { screenshot: "page" },
    play: async ({ canvas, userEvent }) => {
      // TEMPORARY (#8468): where the play's time goes in WebKit.
      let since = performance.now();
      const cellName = (
        (globalThis as Record<string, unknown>).__PURLIS_STORY_CELL__ as
          { name?: string } | undefined
      )?.name;
      console.log(`K0 at ${cellName} start ${Math.round(since)}`);
      const lap = (step: string) => {
        const now = performance.now();
        console.log(`K0 timing: ${step} ${Math.round(now - since)} ms`);
        since = now;
      };
      const scroller = canvas.getByTestId("scroller");
      const pinned = canvas.getByTestId("pinned");
      const list = canvas.getByRole("grid", { name: "Folders" });
      const purlis = inRepo("purlis");
      // The very long branch is among purlis's folders; the range ends there.
      const last = purlis.findIndex((row) => row.name.length > 100);
      const first = last - 3;
      if (first < 0) throw new Error("the rows hold no very long branch past purlis's third");
      // A title is carried by several folders, so a folder is found by its place: purlis's
      // folders are the list's first rows that are not a fold's line.
      const row = (at: number) => {
        const found = within(list)
          .getAllByRole("row")
          .filter((one) => !one.hasAttribute("data-fold"))[at];
        if (found === undefined) throw new Error(`no folder is drawn at ${at + 1}`);
        return found;
      };
      const line = within(list).getByRole("row", { name: `purlis, ${purlis.length}` });
      lap("queries");

      // L3: scrolled so the range's first row is a little under the top, purlis's line sticks.
      scroller.scrollTop += boxOf(row(first)).top - boxOf(scroller).top - boxOf(line).height * 3;
      await drawn();
      await waitFor(() => expect(boxOf(line).top).toBeCloseTo(boxOf(pinned).bottom, 0));
      lap("scrolled and stuck");
      await expect(boxOf(line).top, "purlis's line has scrolled away").toBeGreaterThan(
        boxOf(scroller).top,
      );

      // L2: every name drawn is cut at a word, and the very long branch is cut.
      await untilFitted(list);
      lap("untilFitted");
      expectCutAtWords(list, "the list's names");
      lap("expectCutAtWords list");
      await expect(row(last).querySelector('[data-part="cut-words"]')).toHaveAttribute(
        "data-cut",
        "true",
      );

      // L1: a ⌘-click chooses one folder and runs nothing; a ⇧-click the range on to the branch.
      const command = COMMAND();
      await userEvent.keyboard(`{${command}>}`);
      await userEvent.click(row(first));
      lap("cmd-click");
      await userEvent.keyboard(`{/${command}}`);
      await waitFor(() => expect(row(first)).toHaveAttribute("aria-selected", "true"));
      lap("first selected");
      await expect(within(document.body).queryByRole("dialog")).toBeNull();
      await userEvent.keyboard("{Shift>}");
      await userEvent.click(row(last));
      lap("shift-click");
      await userEvent.keyboard("{/Shift}");
      for (let at = first; at <= last; at++)
        await expect(row(at)).toHaveAttribute("aria-selected", "true");
      await expect(within(list).getAllByRole("row", { selected: true })).toHaveLength(4);
      lap("range asserted");
      await expect(within(document.body).queryByRole("dialog")).toBeNull();

      // L4: Enter on the focused row opens the confirm list of the four chosen folders.
      const opener = row(last);
      await untilFocused(() => opener, "the keyboard is on the range's last folder");
      lap("focused opener");
      await userEvent.keyboard("{Enter}");
      const dialog = await within(document.body).findByRole("dialog", {
        name: "Put folders away?",
      });
      await waitFor(() => expect(dialog).toBeVisible());
      lap("dialog open and visible");
      const goes = within(dialog).getByRole("grid", { name: /^Goes/ });
      await waitFor(() =>
        expect(goes.querySelectorAll('[role="row"][data-confirm-item]')).toHaveLength(4),
      );
      for (let at = first; at <= last; at++)
        await expect(within(goes).getByRole("row", { name: purlis[at].name })).toBeVisible();
      lap("goes rows");

      // L3 with L4: the dialog stands over the stuck line, and is drawn whole above it.
      await expect(
        intersect(boxOf(line), boxOf(dialog)),
        "the stuck line stands under part of the dialog",
      ).toBe(true);
      await untilSettled(dialog);
      lap("untilSettled");
      expectDrawnWhole(dialog, "The confirm list over the list", [pinned, line]);
      lap("expectDrawnWhole");

      // L2 with L4: every name the confirm list draws ends at a word.
      expectTheListsNamesEndAtAWord(dialog, "the confirm list's names");
      lap("dialog names");
      // Pictured with the confirm list over the list, before Esc takes it away.
      await pictureNow();
      lap("pictureNow");

      // L4 with L1: Esc closes it, and the keyboard is back on the row that opened it.
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
      lap("escape closed");
      await expect(canvas.getByTestId("said")).toHaveTextContent("Cancelled");
      await untilFocused(() => opener, "Esc: the keyboard is back on the row that opened it");
      lap("focus back");
      await expect(opener).toHaveAccessibleName(purlis[last].name);
      await focusLandsOnANamedElement("Esc");
      lap("named element");
      console.log(`K0 at ${cellName} end ${Math.round(performance.now())}`);
    },
  };

// TEMPORARY (#8468): the same play three more times in every cell, unpictured, so one run of
// the stories shows whether it passes every time in WebKit. Taken out before merge.
const again: Story = {
  ...a_confirm_list_of_chosen_cut_names_opens_above_the_sticky_line_and_gives_focus_back,
  parameters: { screenshot: false },
};
export const repeat_1_of_k0s_play: Story = {
  ...again,
  parameters: { screenshot: false, a11y: { test: "off" } },
};
export const repeat_2_of_k0s_play: Story = again;
export const repeat_3_of_k0s_play: Story = again;
