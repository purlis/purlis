// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The confirm list** (#8118, L4 of map #7990): what goes and what stays, before an act that
 * removes or clears folders. Nothing opens it yet; phase 2's U5 and phase 4's U10 will. Its
 * folders are typed items in two repos (`purlis` and `site`) of the 168-folder, 253 GB case,
 * built here (spec.md, R-569); the acts' titles, descriptions and buttons are design UI.8's, as
 * story data. Every story draws a dialog, so every picture is of the page.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useRef, useState } from "react";
import { expect, waitFor, within } from "storybook/test";
import {
  atTwiceTheText,
  expectReadableAtTwiceTheText,
  pictureNow,
  pinnedNow,
  untilFocused,
} from "../../stories.testkit";
import { Button } from "../button/Button";
import { Checkbox } from "../choice/Checkbox";
import { List, ListRow } from "../list/List";
import { RowLabel } from "../list/Row";
import { expectCutAtWords, untilFitted } from "../list/cutAtWords.testkit";
import { drawnCut } from "../drawnCut";
import { ConfirmList, type ConfirmListProps } from "./ConfirmList";
import { focusLandsOnANamedElement } from "./closed.testkit";
import {
  ALREADY_FINISHED,
  NOT_FINISHED,
  type FolderSize,
  type Going,
  type Staying,
} from "./confirmWords";

/** The time every story reads as now (T3's pinned now, R-607). */
const NOW = "2026-11-29T12:00:00Z";
const NOW_S = Date.parse(NOW) / 1000;
const GB = 1e9;

/** Titles of the #7997 and #7998 prototypes' folders, long and short, copied as data. */
const TITLES = [
  "The in-app chat path is deleted: chats run only in the session host",
  "Forget always names the machine that keeps the runner",
  "H20: the new-chat picker reads the project's policy once, not per persona",
  "Pane links: file-link follow-ups",
  "Risk on the row, and a deliberate press",
  "Kept task screens: kept at a quit, a Settings switch, and the number's size",
  "Secret ask: the end-to-end check and final security review",
  "The Skill studio marks hints and shows an org's skill controls",
  "Runners: where a carried sign-in waits, and which runners carry",
  "SC-4: Hibernate greyed on a runner's chat, with the core's reason",
  "Draw the pictures of the hibernated chat's stories (fixes main)",
  "NO-3 follow-ups: Start fresh keeps its place and warns mid-turn; focus after Forget",
  "Counts that wait on you are round badges in the ✋'s colour",
  "Open link and Copy link on the terminal's menu",
  "Card family: a pressable card member for the welcome's doors and repo cards",
  "A task's record lists the files it changed",
  "Dependency updates to green: rust group, Rust 1.100, web, Playwright 1.65, site",
  "A chat removes finished branch folders when nothing real would be lost",
  "CI: a draft pull request runs no macOS job; marking it ready runs them",
  "story-baselines-pull: remove its download and unpack folder on every finish",
  "Skill studio: preview a chat started in a clone",
  "One settings search across every level, with Set here; every setting a palette row",
  "Narrow windows fold panes to rails",
  "Status bar: the Notices dot sits at the bell's corner again",
  "Pane links: OSC 8 hyperlinks, with an ask when their words name another target",
  "Release: a red main ci stops the dev build without a red job",
  "While you were away: one summary of what happened",
  "A pool's limits: team defaults and a highest allowed on cluster pools",
];

/** A size of the case's folders, in tenths of a GB: 0.1 GB to 2.6 GB, by a fixed stride. */
const tenthsOf = (at: number) => ((at * 37) % 26) + 1;
/** The case's whole: 253 GB, the first folder holding what the others do not. */
const WHOLE_TENTHS = 2530;
const REST_TENTHS = Array.from({ length: 167 }, (_, at) => tenthsOf(at + 1)).reduce(
  (a, b) => a + b,
  0,
);

/** The 168 folders of the smart-ide case: 120 in `purlis`, 48 in `site`, 253 GB in all. */
const FOLDERS: Going[] = Array.from({ length: 168 }, (_, at) => ({
  id: `folder-${at + 1}`,
  name:
    TITLES[at % TITLES.length] +
    (at >= TITLES.length ? ` (${Math.floor(at / TITLES.length) + 1})` : ""),
  repo: at < 120 ? "purlis" : "site",
  branch: at % 3 === 0 ? "deleted" : "kept",
  size: {
    state: "known",
    total: ((at === 0 ? WHOLE_TENTHS - REST_TENTHS : tenthsOf(at)) * GB) / 10,
    measured_at: NOW_S - 600,
    stale: false,
  },
}));

const known = (total: number): FolderSize => ({
  state: "known",
  total,
  measured_at: NOW_S - 600,
  stale: false,
});
const unmeasured: FolderSize = { state: "not_measured" };
const bytesOf = (goes: readonly Going[]) =>
  goes.reduce((sum, one) => sum + (one.size.state === "known" ? one.size.total : 0), 0);
const unmeasuredIn = (goes: readonly Going[]) =>
  goes.filter((one) => one.size.state !== "known").length;
const staying = (from: Going, reason: string): Staying => ({
  id: from.id,
  name: from.name,
  repo: from.repo,
  reason,
});

/** Design UI.8's Put away line, as story data. */
const PUT_AWAY = {
  title: "Put folders away?",
  description:
    "Each folder is removed and its branch is kept, so it can be cut again from the branch.",
  act: "Put away",
} as const;
/** Design UI.8's Review what can go line, as story data. */
const REVIEW = {
  title: "Remove what can go?",
  description:
    "Finished folders are removed and their merged branches deleted. Dormant folders are put away: their branches are kept.",
  act: "Remove",
} as const;

type Shown = Omit<ConfirmListProps, "onClose" | "onAct" | "bytes" | "unmeasured" | "returnTo"> & {
  bytes?: number;
  unmeasured?: number;
};

/**
 * **A confirm list over a view**: opened from a button in a tile, beside the tile's filter and
 * the view's list, which the focus goes back to as it closes. Below the view, what was answered.
 */
function Opened({
  list,
  answer = "at once",
  drop = "nothing",
}: {
  list: Shown;
  /** When the act answers: at once, or once the story's Answer is pressed. */
  answer?: "at once" | "when told";
  /** What the view loses while the list is open. */
  drop?: "nothing" | "the opener" | "the opener and the filter";
}) {
  const [open, setOpen] = useState(false);
  const [said, setSaid] = useState("Not answered yet");
  const [acts, setActs] = useState(0);
  const [lost, setLost] = useState<"nothing" | "the opener" | "the opener and the filter">(
    "nothing",
  );
  const [dropping, setDropping] = useState(drop !== "nothing");
  const held = useRef<(() => void) | null>(null);
  const filter = useRef<HTMLButtonElement>(null);
  const view = useRef<HTMLDivElement>(null);
  const close = (how: string) => {
    setSaid(how);
    setOpen(false);
  };
  return (
    <div style={{ display: "grid", gap: "var(--space-3)", justifyItems: "start" }}>
      <section aria-label="Finished">
        {lost !== "the opener and the filter" && (
          <Button ref={filter} variant="ghost">
            Finished
          </Button>
        )}
        {lost === "nothing" && (
          <Button
            onPress={() => {
              setOpen(true);
              // Gone once the list is up, not as it opens.
              if (dropping) setTimeout(() => setLost(drop === "nothing" ? "the opener" : drop), 0);
            }}
          >
            {list.act}…
          </Button>
        )}
      </section>
      {drop === "nothing" && (
        <Checkbox isSelected={dropping} onChange={setDropping}>
          The opener goes while the list is open
        </Checkbox>
      )}
      <div ref={view}>
        <List aria-label="Branch folders" size="sm">
          {FOLDERS.slice(0, 3).map((one) => (
            <ListRow key={one.id} id={one.id} textValue={one.name}>
              <RowLabel>{one.name}</RowLabel>
            </ListRow>
          ))}
        </List>
      </div>
      <p role="status" style={{ margin: 0 }}>
        {said} · {acts === 1 ? "1 act" : `${acts} acts`}
      </p>
      {answer === "when told" && <Button onPress={() => held.current?.()}>Answer</Button>}
      {open && (
        <ConfirmList
          {...list}
          bytes={list.bytes ?? bytesOf(list.goes)}
          unmeasured={list.unmeasured ?? unmeasuredIn(list.goes)}
          onClose={() => {
            close("Cancelled");
            if (drop === "nothing") setLost("nothing");
          }}
          onAct={() => {
            setActs((was) => was + 1);
            const answered = () => {
              close("Answered");
              if (drop === "nothing") setLost("nothing");
            };
            if (answer === "at once") {
              answered();
              return Promise.resolve();
            }
            return new Promise<void>((done) => {
              held.current = () => {
                answered();
                done();
              };
            });
          }}
          returnTo={[
            () => filter.current,
            () => view.current?.querySelector<HTMLElement>('[role="grid"]') ?? null,
          ]}
        />
      )}
    </div>
  );
}

const meta = {
  component: Opened,
  decorators: [pinnedNow(NOW)],
  parameters: { screenshot: "page" },
} satisfies Meta<typeof Opened>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The keyboard and pointer a story's run hands its `play`. */
type User = Parameters<NonNullable<Story["play"]>>[0]["userEvent"];

/** Opens the list from its button, and hands back the dialog. */
async function opened(userEvent: User, name: string): Promise<HTMLElement> {
  const page = within(document.body);
  await userEvent.click(page.getByRole("button", { name: /…$/ }));
  return page.findByRole("dialog", { name });
}

/** The list named by its head, in `dialog`. */
const listOf = (dialog: HTMLElement, head: "Goes" | "Stays") =>
  within(dialog).getByRole("grid", { name: new RegExp(`^${head}\\b`) });

/** The items of a list, by their names, the "N more" line and group heads left out. */
const itemsOf = (list: HTMLElement) => [
  ...list.querySelectorAll<HTMLElement>('[role="row"][data-confirm-item]'),
];

/** The summary the footer says. */
const summaryOf = (dialog: HTMLElement) =>
  dialog.querySelector('[data-scope="dialog"][data-part="summary"]')?.textContent ?? "";

/** The twelve going in the put-away list: 41 GB measured, and one not measured yet. */
const PUT_AWAY_SIZES = [1, 1.5, 2, 2.5, 3, 3.5, 4, 4.5, 5, 5.5, 8.5];
const PUT_AWAY_GOES: Going[] = [
  ...PUT_AWAY_SIZES.map((size, at) => ({
    ...FOLDERS[at + 1],
    branch: "kept" as const,
    size: known(size * GB),
  })),
  { ...FOLDERS[12], branch: "kept", size: unmeasured },
];

/**
 * **`a_put_away_list_shows_what_goes_and_what_stays`** (R-361): 12 go and 3 stay. Goes is largest
 * first with its unmeasured item last; each says its repo, "branch kept" and its size; each
 * staying item its reason; the summary; one main button named for the act, and Cancel.
 */
export const BulkPutAwayList: Story = {
  args: {
    list: {
      ...PUT_AWAY,
      goes: PUT_AWAY_GOES,
      stays: [
        staying(FOLDERS[20], "Held by “Fix the parser”"),
        staying(FOLDERS[21], "7 uncommitted files"),
        staying(FOLDERS[22], NOT_FINISHED),
      ],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    const goes = listOf(dialog, "Goes");
    const items = itemsOf(goes);
    await expect(items).toHaveLength(12);
    // Largest first, the one not measured last.
    const sizes = items.map((item) => item.querySelector("[data-confirm-size]")?.textContent);
    await expect(sizes[0]).toBe("8.5 GB");
    await expect(sizes[1]).toBe("5.5 GB");
    await expect(sizes[11]).toBe("—");
    for (const item of items) {
      await expect(item).toHaveTextContent(/purlis · branch kept/);
    }
    const stays = itemsOf(listOf(dialog, "Stays"));
    await expect(
      stays.map((item) => item.querySelector("[data-confirm-reason]")?.textContent),
    ).toEqual(["Held by “Fix the parser”", "7 uncommitted files", NOT_FINISHED]);
    await expect(summaryOf(dialog)).toBe(
      "12 folders go, at least 41.0 GB back · 1 not measured · 3 stay",
    );
    const answers = within(dialog)
      .getAllByRole("button")
      .filter((one) => one.closest('[data-part="actions"]'));
    await expect(answers.map((one) => one.textContent)).toEqual(["Cancel", "Put away"]);
    await pictureNow();
  },
};

const REVIEW_GOES: Going[] = [
  { ...FOLDERS[30], branch: "deleted", size: known(1.2 * GB) },
  { ...FOLDERS[31], branch: "kept", size: unmeasured },
  { ...FOLDERS[121], branch: "kept", size: known(1.8 * GB) },
  { ...FOLDERS[32], branch: "deleted", size: { state: "failed", why: "du could not read it" } },
];

/**
 * **`a_disk_pressure_review_reads_both_branch_fates_and_the_unmeasured_summary`** (R-361):
 * "branch deleted" and "branch kept", two not measured, and the summary that claims no more.
 */
export const DiskPressureReview: Story = {
  args: {
    list: {
      ...REVIEW,
      goes: REVIEW_GOES,
      stays: [staying(FOLDERS[40], ALREADY_FINISHED), staying(FOLDERS[41], "#8005 is open")],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Remove what can go?");
    const items = itemsOf(listOf(dialog, "Goes"));
    await expect(
      items.map((item) => item.querySelector("[data-confirm-fate]")?.textContent),
    ).toEqual(["branch kept", "branch deleted", "branch kept", "branch deleted"]);
    await expect(summaryOf(dialog)).toBe(
      "4 folders go, at least 3.0 GB back · 2 not measured · 2 stay",
    );
    await pictureNow();
  },
};

/** The singular forms, on a two-item list: "1 folder goes" and "1 stays". */
export const OneGoesOneStays: Story = {
  args: {
    list: {
      ...PUT_AWAY,
      goes: [{ ...FOLDERS[2], branch: "kept", size: known(2.4 * GB) }],
      stays: [staying(FOLDERS[3], NOT_FINISHED)],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    await expect(summaryOf(dialog)).toBe("1 folder goes, 2.4 GB back · 1 stays");
    await pictureNow();
  },
};

/**
 * **`a_list_with_nothing_going_offers_no_main_act`** (R-361): no Goes list, the summary of what
 * stays alone, the main button unavailable with its hint, and Cancel closes.
 */
export const NothingGoes: Story = {
  args: {
    list: {
      ...PUT_AWAY,
      goes: [],
      stays: [staying(FOLDERS[4], NOT_FINISHED), staying(FOLDERS[5], "A chat is working in it")],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    await expect(within(dialog).queryByRole("grid", { name: /^Goes\b/ })).toBeNull();
    await expect(summaryOf(dialog)).toBe("2 stay");
    const main = within(dialog).getByRole("button", { name: "Put away" });
    await expect(main).toHaveAttribute("aria-disabled", "true");
    await expect(main).toHaveAccessibleDescription("Nothing in this list can go.");
    await pictureNow();
    await userEvent.click(main);
    await expect(within(document.body).getByRole("status", { hidden: true })).toHaveTextContent(
      "· 0 acts",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
  },
};

/**
 * **`the_main_button_waits_for_its_answer`** (R-361): pressed, the main button is unavailable
 * with "Waiting for the answer." until the act answers, and a second press does nothing; once
 * answered, the list closes.
 */
export const WaitsForItsAnswer: Story = {
  args: {
    answer: "when told",
    list: { ...PUT_AWAY, goes: PUT_AWAY_GOES.slice(0, 3), stays: [] },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    const main = within(dialog).getByRole("button", { name: "Put away" });
    await userEvent.click(main);
    await waitFor(() => expect(main).toHaveAttribute("aria-disabled", "true"));
    await expect(main).toHaveAccessibleDescription("Waiting for the answer.");
    await userEvent.click(main);
    const status = within(document.body).getByRole("status", { hidden: true });
    await expect(status).toHaveTextContent("· 1 act");
    await pictureNow();
    // The story's Answer is behind the dialog: the act answers as the core would.
    within(document.body).getByRole("button", { name: "Answer", hidden: true }).click();
    await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
    await expect(status).toHaveTextContent("Answered · 1 act");
  },
};

/**
 * **`a_changed_item_is_marked`** (R-361): the two items its caller marks changed each draw
 * "Changed", described "This changed since the list opened."; the others draw no mark.
 */
export const ChangedItems: Story = {
  args: {
    list: {
      ...PUT_AWAY,
      goes: [
        // Stale and changed: two sentences, each its own.
        {
          ...FOLDERS[70],
          branch: "kept",
          size: { state: "known", total: 9 * GB, measured_at: NOW_S - 2 * 3600, stale: true },
          changed: true,
        },
        ...PUT_AWAY_GOES.slice(0, 5).map((one, at) => ({ ...one, changed: at === 1 || at === 3 })),
      ],
      stays: [],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    const items = itemsOf(listOf(dialog, "Goes"));
    const marked = items.filter((item) => item.querySelector("[data-confirm-changed]") !== null);
    await expect(marked).toHaveLength(3);
    for (const item of marked) {
      await expect(item.querySelector("[data-confirm-changed]")).toHaveTextContent("Changed");
      await expect(item).toHaveAccessibleDescription(/This changed since the list opened\./);
    }
    for (const item of items.filter((one) => !marked.includes(one)))
      await expect(item).not.toHaveAccessibleDescription(/changed/);
    // The stale and changed one, largest, first: each sentence whole in its own place.
    const both = items[0];
    await expect(both).toHaveAccessibleDescription(
      "Measured 2 hours ago This changed since the list opened.",
    );
    await pictureNow();
    // The row's tooltip, as the keyboard is on it, is its size's alone.
    await untilFocused(() => both, "the list starts on its first item");
    await userEvent.keyboard("{ArrowDown}{ArrowUp}");
    await waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')?.textContent).toBe("Measured 2 hours ago"),
    );
    await userEvent.keyboard("{Escape}");
    // The mark's own, under the pointer.
    const mark = both.querySelector<HTMLElement>("[data-confirm-changed]");
    if (mark === null) throw new Error("the stale and changed item draws no Changed mark");
    // A pointer comes to the page first, as the family's own tooltip tests do.
    await userEvent.hover(document.body);
    await userEvent.hover(mark);
    await waitFor(() =>
      expect(
        [...document.querySelectorAll('[role="tooltip"]')].map((one) => one.textContent),
      ).toContain("This changed since the list opened."),
    );
  },
};

/**
 * **`each_list_is_one_tab_stop_that_the_keys_scroll`** (R-362): 42 go and 2 stay. Tab from the
 * title reaches Goes once, Stays once, then the answers; in Goes ↓ walks the seven in sight, then
 * "35 more: scroll the list", which takes the focus and scrolls the next ones into sight; End
 * reaches the last item, and the line is gone.
 */
export const LongLists: Story = {
  args: {
    list: {
      ...PUT_AWAY,
      goes: FOLDERS.slice(40, 82).map((one) => ({ ...one, branch: "kept" as const })),
      stays: [staying(FOLDERS[90], NOT_FINISHED), staying(FOLDERS[91], ALREADY_FINISHED)],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    const goes = listOf(dialog, "Goes");
    const stays = listOf(dialog, "Stays");
    const items = itemsOf(goes);
    await untilFocused(() => items[0], "the list starts on Goes' first item");
    await pictureNow();
    // One stop each: Stays, Cancel, Put away, and round to Goes.
    const stops: string[] = [];
    for (let step = 0; step < 4; step += 1) {
      await userEvent.tab();
      const at = document.activeElement;
      stops.push(
        goes.contains(at) ? "Goes" : stays.contains(at) ? "Stays" : (at?.textContent ?? "the page"),
      );
    }
    await expect(stops).toEqual(["Stays", "Cancel", "Put away", "Goes"]);
    // Back on Goes' first item: ↓ walks the seven in sight, then the line.
    await expect(document.activeElement).toBe(items[0]);
    for (let step = 1; step < 7; step += 1) {
      await userEvent.keyboard("{ArrowDown}");
      await expect(document.activeElement).toBe(items[step]);
    }
    // Under the seventh: the 35 below the box.
    const more = within(goes).getByRole("row", { name: "35 more: scroll the list" });
    await userEvent.keyboard("{ArrowDown}");
    await expect(document.activeElement).toBe(more);
    // Focus on it scrolls the next items into sight, and it counts what is still below.
    await waitFor(() => expect(inSight(goes, items[7])).toBe(true));
    await waitFor(() => expect(more).toHaveAccessibleName("28 more: scroll the list"));
    // ↓ from it goes on to the first item it brought into sight.
    await userEvent.keyboard("{ArrowDown}");
    await expect(document.activeElement).toBe(items[7]);
    await userEvent.keyboard("{End}");
    await expect(document.activeElement).toBe(items[41]);
    await waitFor(() =>
      expect(within(goes).queryByRole("row", { name: /more: scroll the list$/ })).toBeNull(),
    );
  },
};

/** Whether `item` is wholly inside `list`'s box. */
function inSight(list: HTMLElement, item: HTMLElement): boolean {
  const box = list.getBoundingClientRect();
  const one = item.getBoundingClientRect();
  return one.top >= box.top - 0.5 && one.bottom <= box.bottom + 0.5;
}

/**
 * **`group_heads_are_named_and_the_keys_pass_over_them`** (R-362): 12 go under two heads, each
 * a group with its name; ↓ from the first group's last item lands on the second's first; Goes is
 * still one stop; the seven in sight count items only.
 */
export const GroupHeads: Story = {
  args: {
    list: {
      title: "Mark folders done?",
      description: "Nothing is pushed or merged, and each branch is kept when its folder goes.",
      act: "Mark done",
      goes: [
        ...FOLDERS.slice(50, 55).map((one) => ({
          ...one,
          branch: "kept" as const,
          group: "Becomes finished",
        })),
        ...FOLDERS.slice(55, 62).map((one) => ({
          ...one,
          branch: "kept" as const,
          group: "Stays where it is",
        })),
      ],
      stays: [],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Mark folders done?");
    const goes = listOf(dialog, "Goes");
    const first = within(goes).getByRole("rowgroup", { name: "Becomes finished" });
    const second = within(goes).getByRole("rowgroup", { name: "Stays where it is" });
    const items = itemsOf(goes);
    await expect(items).toHaveLength(12);
    await untilFocused(() => items[0], "the list starts on Goes' first item");
    for (let step = 1; step < 5; step += 1) await userEvent.keyboard("{ArrowDown}");
    await expect(first.contains(document.activeElement)).toBe(true);
    await userEvent.keyboard("{ArrowDown}");
    await expect(document.activeElement).toBe(items[5]);
    await expect(second.contains(document.activeElement)).toBe(true);
    // Seven items in sight across both groups, the heads not counted: five below them.
    await expect(within(goes).getByRole("row", { name: "5 more: scroll the list" })).toBeVisible();
    await pictureNow();
    await userEvent.tab();
    await expect(goes.contains(document.activeElement)).toBe(false);
    await userEvent.tab({ shift: true });
    await expect(goes.contains(document.activeElement)).toBe(true);
  },
};

/**
 * **`each_size_slot_state_reads_its_words_and_its_name`** (R-585): a quiet "—" named "Not
 * measured yet"; "Size unknown" with its cause as its tooltip; a known size, the `du` figure; a
 * stale size measured 2 hours before the pinned now, its number kept, "Measured 2 hours ago" as
 * its tooltip and its description; unknown sizes last.
 */
export const SizeSlots: Story = {
  args: {
    list: {
      ...REVIEW,
      goes: [
        { ...FOLDERS[60], branch: "kept", size: unmeasured },
        { ...FOLDERS[61], branch: "deleted", size: known(4.2 * GB) },
        { ...FOLDERS[62], branch: "kept", size: { state: "failed", why: "du could not read it" } },
        {
          ...FOLDERS[63],
          branch: "deleted",
          size: { state: "known", total: 2.6 * GB, measured_at: NOW_S - 2 * 3600, stale: true },
        },
      ],
      stays: [],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Remove what can go?");
    const items = itemsOf(listOf(dialog, "Goes"));
    const slot = (at: number) => items[at].querySelector<HTMLElement>("[data-confirm-size]");
    await expect(slot(0)).toHaveTextContent("4.2 GB");
    await expect(items[0]).not.toHaveAccessibleDescription(/Measured/);
    await expect(slot(1)).toHaveTextContent("2.6 GB");
    await expect(items[1]).toHaveAccessibleDescription("Measured 2 hours ago");
    await expect(slot(2)).toHaveTextContent("—");
    await expect(within(items[2]).getByRole("img", { name: "Not measured yet" })).toBe(
      slot(2)?.querySelector('[role="img"]'),
    );
    await expect(slot(3)).toHaveTextContent("Size unknown");
    await pictureNow();
    // The tooltips, shown as the keyboard comes to each row.
    await untilFocused(() => items[0], "the list starts on its first item");
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')).toHaveTextContent("Measured 2 hours ago"),
    );
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    await waitFor(() =>
      expect(document.querySelector('[role="tooltip"]')).toHaveTextContent("du could not read it"),
    );
  },
};

/** **At twice the text** (R-464's stand-in): nothing scrolls sideways, no item lies over another,
 *  the seven-item box and the summary unbroken. */
export const AtTwiceTheText: Story = {
  decorators: [atTwiceTheText],
  args: BulkPutAwayList.args,
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    const items = itemsOf(listOf(dialog, "Goes"));
    expectReadableAtTwiceTheText(items.slice(0, 7));
    // The summary whole, never cut to fit its line.
    const summary = dialog.querySelector<HTMLElement>('[data-scope="dialog"][data-part="summary"]');
    await expect(summary).toHaveTextContent(
      "12 folders go, at least 41.0 GB back · 1 not measured · 3 stay",
    );
    await expect(summary && summary.scrollWidth <= summary.clientWidth).toBe(true);
    await pictureNow();
  },
};

/** A list of two going and none staying, for the closes. */
const TWO_GO: Shown = { ...PUT_AWAY, goes: PUT_AWAY_GOES.slice(0, 2), stays: [] };

/** Until the opener has gone, as the view takes it away while the list is up. */
const untilTheOpenerIsGone = () =>
  waitFor(() =>
    expect(within(document.body).queryByRole("button", { name: /…$/, hidden: true })).toBeNull(),
  );

/**
 * **`a_closed_confirm_list_returns_focus_to_its_opener_then_its_tile_then_the_list`** (R-391):
 * closed by Cancel, the keyboard is on its opener.
 */
export const ReturnsToItsOpener: Story = {
  args: { list: TWO_GO },
  play: async ({ userEvent }) => {
    const opener = within(document.body).getByRole("button", { name: "Put away…" });
    const dialog = await opened(userEvent, "Put folders away?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await untilFocused(() => opener, "Cancel: the keyboard is back on the opener");
    await expect(statusOf()).toHaveTextContent("Cancelled · 0 acts");
  },
};

/** What the view says was answered, under it. */
const statusOf = () => within(document.body).getByRole("status", { hidden: true });

/** With its opener gone while it is open, closed by Esc, the keyboard is on the tile's filter. */
export const ReturnsToItsTile: Story = {
  args: { drop: "the opener", list: TWO_GO },
  play: async ({ userEvent }) => {
    await opened(userEvent, "Put folders away?");
    await untilTheOpenerIsGone();
    await userEvent.keyboard("{Escape}");
    await untilFocused(
      () => within(document.body).queryByRole("button", { name: "Finished" }),
      "Esc with the opener gone: the keyboard is on the tile's filter",
    );
    await expect(statusOf()).toHaveTextContent("Cancelled · 0 acts");
  },
};

/**
 * **While the answer is out, Cancel and Esc still close** (R-361): the main button waits, the
 * ways out do not. Pressed, then Esc; pressed again, then Cancel.
 */
export const ClosesWhileTheAnswerIsOut: Story = {
  args: { answer: "when told", list: TWO_GO },
  play: async ({ userEvent }) => {
    for (const how of ["Esc", "Cancel"] as const) {
      const dialog = await opened(userEvent, "Put folders away?");
      const main = within(dialog).getByRole("button", { name: "Put away" });
      await userEvent.click(main);
      await waitFor(() => expect(main).toHaveAccessibleDescription("Waiting for the answer."));
      if (how === "Esc") {
        // Pictured while it waits, before Esc takes it away.
        await pictureNow();
        await userEvent.keyboard("{Escape}");
      } else await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
      await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
      await expect(statusOf()).toHaveTextContent(
        how === "Esc" ? "Cancelled · 1 act" : "Cancelled · 2 acts",
      );
    }
  },
};

/** With the opener and the filter both gone, closed by its main button, it is on the list. */
export const ReturnsToTheList: Story = {
  args: { drop: "the opener and the filter", list: TWO_GO },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Put folders away?");
    await untilTheOpenerIsGone();
    await userEvent.click(within(dialog).getByRole("button", { name: "Put away" }));
    await untilFocused(
      () =>
        within(document.body)
          .getByRole("grid", { name: "Branch folders" })
          .querySelector('[role="row"]') ??
        within(document.body).getByRole("grid", { name: "Branch folders" }),
      "the main button with both gone: the keyboard is on the list",
    );
  },
};

/**
 * **`focus_lands_on_a_named_element_after_every_dialog`** (R-591): closed by its main button, by
 * Cancel and by Esc, with its opener there and gone, the keyboard is each time on an element
 * with a name, never the page.
 */
export const FocusLandsOnANamedElement: Story = {
  args: ReturnsToItsOpener.args,
  play: async ({ userEvent }) => {
    const page = within(document.body);
    for (const gone of [false, true]) {
      const box = page.getByRole("checkbox", { name: "The opener goes while the list is open" });
      if ((box as HTMLInputElement).checked !== gone) await userEvent.click(box);
      for (const how of ["main", "Cancel", "Esc"] as const) {
        const dialog = await opened(userEvent, "Put folders away?");
        if (gone) await untilTheOpenerIsGone();
        if (how === "Esc") await userEvent.keyboard("{Escape}");
        else
          await userEvent.click(
            within(dialog).getByRole("button", { name: how === "main" ? "Put away" : "Cancel" }),
          );
        await waitFor(() => expect(page.queryByRole("dialog")).toBeNull());
        await focusLandsOnANamedElement(`${how}, the opener ${gone ? "gone" : "there"}`);
      }
    }
  },
};

/** **The narrowed list's very long branch**, as words (#7998's `AVeryLongBranchName`). */
const LONG =
  "when a person clicks a branch in the repos view the sidebar file list opens narrowed to that branch folder and says so";

/**
 * **`a_confirm_list_cuts_its_names_at_words`** (D8.8, C81; #7990): a very long name going, changed
 * and measured hours ago, beside going and staying names of the case. Every drawn name is whole or
 * whole words then "…", fitting its row beside its repo, its branch's fate or reason, its mark and
 * its size; no label is cut by the stylesheet; each row is still named and heard by its whole name.
 */
export const NamesCutAtWords: Story = {
  args: {
    list: {
      ...REVIEW,
      goes: [
        {
          id: "the-long-one",
          name: LONG,
          repo: "purlis",
          branch: "deleted",
          size: { state: "known", total: 12.4 * GB, measured_at: NOW_S - 3 * 3600, stale: true },
          changed: true,
        },
        ...PUT_AWAY_GOES.slice(0, 4),
        {
          id: "a-short-one",
          name: "Chat pane band rows",
          repo: "site",
          branch: "kept",
          size: known(0.4 * GB),
        },
        { ...FOLDERS[12], branch: "kept", size: unmeasured },
      ],
      stays: [
        { id: "the-long-stay", name: LONG, repo: "site", reason: "Held by “Fix the parser”" },
        staying(FOLDERS[22], NOT_FINISHED),
      ],
    },
  },
  play: async ({ userEvent }) => {
    const dialog = await opened(userEvent, "Remove what can go?");
    await untilFitted(dialog);
    expectCutAtWords(dialog, "the confirm list's names");
    // The long name is cut in both lists, and heard whole.
    const long = [...dialog.querySelectorAll<HTMLElement>('[data-part="cut-words"]')].filter(
      (one) => one.querySelector(".sr-only")?.textContent === LONG,
    );
    await expect(long).toHaveLength(2);
    for (const name of long) await expect(name.dataset.cut).toBe("true");
    // A name that fits is drawn whole.
    const short = [...dialog.querySelectorAll<HTMLElement>('[data-part="cut-words"]')].find(
      (one) => one.querySelector(".sr-only")?.textContent === "Chat pane band rows",
    );
    await expect(short?.dataset.cut).toBeUndefined();
    await expect(short?.querySelector('[aria-hidden="true"]')).toHaveTextContent(
      /^Chat pane band rows$/,
    );
    // No label the stylesheet cuts: each is a name cut at words, or fits whole.
    const labels = [...dialog.querySelectorAll<HTMLElement>('[data-part="label"]')];
    const cutByCss = labels.filter(
      (label) => label.querySelector('[data-part="cut-words"]') === null && drawnCut(label),
    );
    await expect(cutByCss.map((one) => one.textContent)).toEqual([]);
    // Each row is named by its whole name, as it was.
    await expect(within(listOf(dialog, "Goes")).getAllByRole("row", { name: LONG })).toHaveLength(
      1,
    );
    await expect(within(listOf(dialog, "Stays")).getAllByRole("row", { name: LONG })).toHaveLength(
      1,
    );
    await pictureNow();
  },
};
