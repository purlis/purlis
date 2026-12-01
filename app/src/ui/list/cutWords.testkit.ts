// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * Test-only: **the names the word cut is tried on, and a measurer that needs no font** (#8116).
 * Until phase 1's typed fixture exists, a ticket's tests build their own rows (spec R-569): 168
 * folders in two repos, `purlis` and `site`, 253 GB in all, in mixed states, named with the long
 * names of the Repos view's and the narrowed list's prototypes (#7997, #7998), copied here as
 * data and never imported from a prototype file.
 */
import type { Measure } from "./wordCut";

/** **Seven pixels a character, in any font**: a measurer whose answers a test can work out. */
export const SEVEN_A_CHARACTER: Measure = (text) => [...text].length * 7;

/** **The narrowed list's very long branch, as words** (#7998's `AVeryLongBranchName`): a
 *  branch of 130 characters and no title, its ticket and id tail dropped. */
export const A_VERY_LONG_BRANCH_NAME =
  "when a person clicks a branch in the repos view the sidebar file list opens narrowed to that branch folder and says so";

/** The titles the prototypes' rows carried, the long ones among them (#7997, #7998). */
const TITLES = [
  "The in-app chat path is deleted: chats run only in the session host",
  "Forget always names the machine that keeps the runner",
  "H20: the new-chat picker reads the project's policy once, not per persona",
  "Kept task screens: kept at a quit, a Settings switch, and the number's size",
  "Secret ask: the end-to-end check and final security review",
  "The Skill studio marks hints and shows an org's skill controls",
  "Runners: where a carried sign-in waits, and which runners carry",
  "SC-4: Hibernate greyed on a runner's chat, with the core's reason",
  "brokered writes: a chat's workspace is read against the app's project",
  "Draw the pictures of the hibernated chat's stories (fixes main)",
  "Fault suite: Pool forgotten and B1–B4 run in the app's remote-pool behaviour tests",
  "NO-3 follow-ups: Start fresh keeps its place and warns mid-turn; focus after Forget",
  "Counts that wait on you are round badges in the ✋'s colour",
  "Pool setup says a pool's host needs Linux 6.12 before a chat is tried",
  "fix: port the purlis.chats second review fixes onto main",
  "fixes main: a menu opened as a tab closes stays open",
  "Open link and Copy link on the terminal's menu",
  "Card family: a pressable card member for the welcome's doors and repo cards",
  "Closed-chat card for chats no dispatch started",
  "Prototype the narrowed file list",
  "Repos view: the needs-you badge",
  "Clear build outputs of finished folders",
  "Fault suite B1 proves the negative",
  "Run grant: execline's programs are turned away",
  "Hibernate the longest-rested chat",
  "Hold chat starts while a prerequisite is open",
  "Guard, a path is no program",
  "Measure folder sizes with du",
  "Closed-PR list per repo, ETag-conditional",
  "Theme specimen — dark contrast floors",
  "Settings; the proxy page",
  "Inbox: Dismiss all with Undo",
  "Chat pane band rows",
  A_VERY_LONG_BRANCH_NAME,
  "4972 finish strip follow ups again",
  "run grant refuse the listed fam",
  "Supercalifragilisticexpialidocious-and-then-some is one word",
  // CJK with spaces, fullwidth punctuation, "…" inside a name, and emoji.
  "設定、 プロキシ 画面 の 修正 を 確認。 次 の 手順",
  "レビュー： 名前 は 単語 で 切る！ そして 次へ",
  "wait… then go on, and draw the rest",
  "Ship it 🚀 before the freeze, then rest 🌙 a while",
  "👩‍💻 pairs on the 🧪 fixture; 🎉 when it passes",
];

/** The states a folder is drawn in. */
export const STATES = ["needs-you", "working", "finished", "dormant"] as const;
export type FolderState = (typeof STATES)[number];

/** A folder's row, as far as the word cut needs it. */
export interface CutRow {
  id: string;
  repo: "purlis" | "site";
  name: string;
  state: FolderState;
  /** Its size in tenths of a GB. */
  tenths: number;
}

/** 253 GB, in tenths, over every row. */
const TOTAL_TENTHS = 2530;

/** **168 folders in two repos** (spec R-569): every title above at least four times, the
 *  states mixed, a quarter of them in `site`, 253 GB in all. */
export const ROWS: readonly CutRow[] = (() => {
  const rows: CutRow[] = [];
  for (let i = 0; i < 168; i++) {
    const tenths = i === 167 ? 0 : (i * 37) % 29;
    rows.push({
      id: `folder-${i}`,
      repo: i % 4 === 0 ? "site" : "purlis",
      name: TITLES[i % TITLES.length],
      state: STATES[(i * 7) % STATES.length],
      tenths,
    });
  }
  const given = rows.reduce((sum, row) => sum + row.tenths, 0);
  rows[167] = { ...rows[167], tenths: TOTAL_TENTHS - given };
  return rows;
})();

/** Every distinct name the rows carry. */
export const NAMES: readonly string[] = [...new Set(ROWS.map((row) => row.name))];
