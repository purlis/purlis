// PROTOTYPE (#10909), throwaway: never merged. Where in the window each of the 144 is opened (154): the menu, the row, the page of
// Settings, or the notice an event brings. It loads nothing of the window, so every part may read it; `one/homes.tsx` fills `way.go`.
import type { Group } from "../whole/ui";

export type On = { name?: string; chat?: string; id?: string };
export const way: { go: (row: number, on?: On) => void; page: (kind: "file" | "note", key: string) => void; settings: (page: string) => void } = { go: () => {}, page: () => {}, settings: () => {} };
let left: number[] = [];
const heard = new Set<() => void>();
export const leftBy = { listen: (one: () => void) => { heard.add(one); return () => { heard.delete(one); }; }, get: () => left, put: (to: number[]) => { left = to; heard.forEach((one) => one()); } };
/** The row of the list, its words in the menu, and whether something is lost by it. */
export type Way = [row: number, says: string, lost?: boolean];
export const WAYS: Record<string, Way[][]> = {
  give: [[[25, "Ask a persona…"], [31, "Use skill…"], [30, "Link to work item…"], [60, "Links in this pane…"]]],
  stop: [[[37, "Stop it and everything below it…"], [38, "Stop all its tasks…"]]],
  task: [[[27, "Brief"], [26, "Answer its question"], [41, "Restart…"]], [[70, "Merge its branch…"], [71, "Discard its folder…", true], [72, "Delete its branch", true]], [[36, "Stop the task…"]]],
  tab: [[[29, "Rename"]]],
  file: [[[32, "Add to a chat…"], [49, "Rename"], [48, "New file"]], [[51, "Delete…", true]]],
  busyFile: [[[32, "Add to a chat…"], [50, "Rename…"], [48, "New file"]], [[51, "Delete…", true]]],
  repo: [[[69, "New branch…"], [68, "Remove from the workspace"]]],
  branch: [[[73, "Push…"], [70, "Merge…"], [74, "Land its pull request…"]], [[71, "Discard its folder…", true]]],
  project: [[[15, "New project…"], [16, "Publish the project…"], [76, "Save all…"]], [[17, "Close the project…"]]],
  workspace: [[[64, "Rename…"], [65, "Its vision"], [66, "Publish…"]], [[67, "Delete…", true]]],
  diff: [[[55, "Undo turn 4…", true], [77, "Changes of its pull request"]]],
  saving: [[[76, "Save all…"], [77, "View changes of request 12"], [75, "Merge request 12 as it stands…"]]],
  report: [[[137, "Pin to workspace…"], [139, "Unpin from the workspace"], [140, "Regenerate…"]], [[61, "Open its link to docs.example.com…"], [141, "Delete the done todo…", true]]],
  vault: [[[88, "New vault…"], [90, "Open vault…"], [89, "How it signs in…"]], [[91, "Delete vault…", true]]],
  secret: [[[93, "Edit value…"], [94, "Rename"], [97, "Remember for a persona…"], [96, "Mark as no 2FA seed…"]], [[95, "Delete…", true]]],
  persona: [[[116, "New persona…"]], [[118, "Delete persona…", true]]],
  studio: [[[122, "New skill…"], [132, "Add a source…"], [133, "Remove a source…", true]]],
  skill: [[[24, "Start it"], [124, "Make my own copy…"], [136, "Resume its grade…"]], [[125, "Rename…"], [126, "Move to another level…"], [131, "Export…"]], [[128, "Archive"], [129, "Deprecate"], [127, "Delete…", true]]],
  pool: [[[110, "Give a token…"], [111, "Revoke its token…", true]], [[107, "Discard held conversations…", true], [101, "Forget the pool…", true]]],
};
/** What a page of Settings opens, beside its settings. */
export const IN_SETTINGS: Record<string, [row: number, name: string, says: string][]> = {
  "you.accounts": [[78, "GitHub", "Sign in…"], [79, "GitLab", "Sign in…"], [80, "Another host", "Sign in with a token…"], [81, "CI files on GitHub", "Allow…"], [83, "Signing on this Mac", "Set up…"], [84, "The signing key of this Mac", "Remove…"], [85, "Studio Mac's signing key", "Remove…"], [86, "The agents' identity on github.com", "Remove…"], [87, "GitLab access for gitlab.com", "Remove…"]],
  "you.profiles": [[114, "claude-second", "Remove…"]],
  "you.machine.phones": [[112, "Another phone", "Pair a phone…"], [113, "Robin's phone", "Remove…"]],
  "you.machine": [[115, "Task screens are kept", "Stop keeping…"]],
  "you.reports": [[21, "The Chats list kept a chat that had ended", "Read"], [19, "What a report holds", "See exactly what is sent"]],
  "you.theme": [[143, "harbour, a draft", "Keep…"]],
  "project.general": [[16, "This project is only on this Mac", "Publish…"]],
  "project.extensions": [[120, "Harbour theme", "Review…"], [121, "Report shelf: Clear old reports", "Run…"]],
  "workspace.live": [[66, "checkout-flow is only on this Mac", "Publish…"]],
};
/** What comes by an event: said as a person would, and the notice it leaves. With no notice it opens by itself. */
export type Came = { row: number; says: string; subject?: string; detail?: string; act?: string };
export const EVENTS: Came[] = [
  { row: 12, says: "A project changed since you approved it" },
  { row: 13, says: "A project asks for other fonts", subject: "lantern asks for other fonts", detail: "The project changed since you approved it.", act: "Review and allow…" },
  { row: 23, says: "A chat waits for its command", subject: "claude-large was never run here", detail: "Address form waits to start.", act: "Approve…" },
  { row: 39, says: "A chat cannot come back", subject: "Address form cannot be resumed", detail: "Its conversation is gone from this Mac.", act: "Forget this chat…" },
  { row: 40, says: "A chat's record is broken", subject: "Address form did not resume", detail: "It can start fresh, with an empty conversation.", act: "Start fresh…" },
  { row: 43, says: "A chat's tasks are blocked by the sandbox", subject: "Two reviewer tasks were blocked", detail: "The sandbox stopped them from reaching a host.", act: "Run them without…" },
  { row: 44, says: "A chat runs without the sandbox", subject: "Make the basket survive a reload has no sandbox", detail: "You restarted it without one at 13:40.", act: "Restart in the sandbox…" },
  { row: 4, says: "Linux lacks its session bus", subject: "The desktop integration is only in part here", detail: "A restart gives purlis all of it.", act: "Restart…" },
  { row: 9, says: "Repos stand outside repos/", subject: "2 repos stand outside repos/", detail: "Doctor can move them.", act: "Fix…" },
  { row: 10, says: "Repos stand outside, and cannot be read", subject: "2 repos may stand outside repos/", detail: "Their folder could not be read at the last check.", act: "Fix" },
  { row: 20, says: "A report was drafted", subject: "A report is ready to read", detail: "The Chats list kept a chat that had ended.", act: "Always send…" },
  { row: 52, says: "An import fails", subject: "2 of 5 files were not imported", detail: "Their names are taken in src/basket.", act: "See which" },
  { row: 109, says: "A runner is kept with work on it", subject: "Runner harbour-2 is kept", detail: "It may hold work that is nowhere else.", act: "Let it go…" },
  { row: 138, says: "A chat wants to pin a page that cannot be", subject: "Address form proposed a pin", detail: "Basket report, for checkout-flow.", act: "Review" },
  { row: 47, says: "You leave a skill with changes" },
  { row: 54, says: "A file moves on under its diff" },
];
/** The question that follows an answer. */
export const NEXT: Record<number, [answer: string, row: number]> = {
  5: ["Restart to update", 3], 99: ["The keys match", 100], 102: ["Remove pool", 103], 105: ["Remove", 106], 107: ["Discard", 108], 143: ["Replace", 144],
};
export const nextOf = (row: number, answer: string) => (NEXT[row] && answer.startsWith(NEXT[row][0]) ? NEXT[row][1] : undefined);

/** The rows of a menu, of what it is on. */
export const groupsOf = (place: string, on: On = {}): Group[] => WAYS[place].map((rows) => ({ rows: rows.map(([row, says, danger]) => ({ id: `m${row}`, says, danger, act: () => { setTimeout(() => way.go(row, on), 60); } })) }));
export const wordsOf = (place: string) => WAYS[place].flat().map(([, says]) => says);
export const byWords = (place: string, says: string, on: On = {}) => { const found = WAYS[place].flat().find(([, words]) => words === says); if (found) setTimeout(() => way.go(found[0], on), 60); return found !== undefined; };
/** The four links that ask, by where they stand in the list of a pane's links. */
export const LINKS: [text: string, says: string, row?: number][] = [
  ["https://forge.example.com/lantern/storefront/pull/12", "Issue or pull request"], ["src/checkout.ts:41", "File"],
  ["https://docs.example.com/basket", "Link, asks first", 56], ["storefront/releases", "Link purlis does not open", 57],
  ["/work/notes/prices.md", "File outside this workspace, asks first", 58], ["docs.example.com", "Its words name another place, asks first", 59],
];
(window as never as { ways: object }).ways = { way, WAYS, IN_SETTINGS, EVENTS, LINKS, NEXT, get leftBy() { return leftBy; } };
