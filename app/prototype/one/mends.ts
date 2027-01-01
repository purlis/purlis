// PROTOTYPE (#10909), throwaway: never merged. What attack 10 changed in the modals (instruction 142), as a layer over the data
// read from today's app, so that a new copy of the data loses none of it. Two questions are open, and stand as in the data:
// whether 34 starts on Cancel while a turn runs, and whether 107 with 108 ask twice.
import { MODALS as READ, type Answer as WasAnswer, type Face as WasFace, type Field, type Listed as WasListed, type Modal as WasModal, type Shape as WasShape } from "./modals-data";

export type { Field };
/** `leaves`: it sends work off this Mac. Not red, for nothing is lost, and never found by Return. */
export type Answer = Omit<WasAnswer, "kind"> & { kind: WasAnswer["kind"] | "leaves" };
export type Shape = WasShape | "It leaves this Mac";
export type Listed = { label: string; rows: { text: string; says?: string; files?: string[] }[] };
export type Face = Omit<WasFace, "answers" | "lists"> & {
  answers: Answer[]; lists: Listed[];
  /** What goes, where to, who can read it, whether it can come back. */
  facts?: [string, string][];
  /** Said under the lists: it is about them. */
  after?: string[];
  /** Every choice has to be made first. */
  needsAll?: boolean;
  /** What another choice makes of the main answer. */
  turn?: (chosen: Record<string, string>) => Partial<Face> | undefined;
};
export type Modal = Face & { /** True, and not needed to answer: behind More. */ details?: string } & Omit<WasModal, keyof WasFace | "shape" | "secondStep"> & { shape: Shape; secondStep?: Face; /** The next step comes by itself, once the other end has done its part. */ comesNext?: boolean };

const NONE = "There is no undo.";
const LEAVES: Shape = "It leaves this Mac";
type Fix = Partial<Modal> | ((was: Modal) => Partial<Modal>);
/** The last answer under other words, of another kind, or both. */
const last = (one: Modal | Face, words?: string, kind?: Answer["kind"]): Answer[] => one.answers.map((each, at) => (at < one.answers.length - 1 ? each : { ...each, words: words ?? each.words, kind: kind ?? each.kind }));
const more = (one: Modal, ...lines: string[]) => [...one.lines, ...lines];
const end = (words?: string, kind?: Answer["kind"], ...lines: string[]): Fix => (one) => ({ answers: last(one, words, kind), lines: more(one, ...lines) });
const quits = (title: string, ...lines: string[]): Fix => (one) => ({ title, lines: more(one, ...lines) });
const under = "Under Make the basket survive a reload";
const TASKS = [{ text: "Write the failing test first", says: "working" }, { text: "Audit every call site of the old formatter", says: "working" }, { text: "Review the storefront change", says: "needs you" }];

const FIXES: Record<number, Fix> = {
  1: (one) => ({ title: "Reopen 7 chats from last time?", answers: [{ words: "Start fresh", kind: "red" }, { words: "Reopen 7 chats", kind: "main" }], returnAnswers: false, lines: more(one, `Start fresh forgets this list. ${NONE}`), lists: one.lists.map((list) => ({ ...list, rows: list.rows.map((row) => (row.text === "tidepool" ? { ...row, says: `${row.says}. This project has changed, so it asks first` } : row)) })), startsOn: "the title", escape: "Nothing" }),
  2: quits("Quit purlis and end 4 chats?", "You can reopen them at the next start. A turn cut off is lost."),
  3: { title: "Restart now and end 4 chats?" },
  4: quits("Restart now and end 4 chats?", "purlis starts again with the full desktop integration."),
  5: (one) => ({ lines: [one.lines[0], "Installing puts the new version in place and ends nothing. Restart to update ends every chat and puts them all back when purlis starts again, or starts fresh, as you pick."], also: [...(one.also ?? []), { when: "On Windows", words: "purlis closes at once to install, so Install opens the question of 3 first, with its list." }] }),
  11: (one) => ({ title: "Open lantern?", after: one.lines, lines: [], startsOn: "the title" }),
  12: (one) => ({ title: "lantern has changed. Open it anyway?", after: one.lines, lines: [], startsOn: "the title" }),
  13: (one) => ({ title: "Allow 1 new font file in lantern?", after: one.lines.slice(2), lines: one.lines.slice(0, 2) }),
  14: (one) => ({ title: "Loosen 3 rules in lantern?", lines: [one.lines[0].replace("Until you accept it", "Until you say yes")], lists: [{ label: "What changes", rows: [
    { text: "Chats would run with no sandbox", says: "sandbox: full to off" },
    { text: "A merge would no longer wait for your yes. It is logged", says: "guards.merge: enforce to log" },
    { text: "Chats may push to release branches", says: "release/*: protected to lifted" },
  ] }], after: one.lines.slice(2), answers: last(one, "Loosen 3 rules"), startsOn: "the title" }),
  15: { turn: (chosen) => (chosen.Protection === "No sandbox" ? { answers: [{ words: "Cancel", kind: "way out" }, { words: "Open without a sandbox", kind: "grant" }] } : undefined) },
  16: (one) => {
    const said = (forge: string, open: boolean): Partial<Face> => ({
      title: `Publish lantern's whole history to ${forge}?`, answers: last(one, open ? "Publish to everyone" : "Publish privately", "leaves").map((each) => (each.kind === "way out" ? { ...each, words: "Cancel" } : each)),
      // Where it goes and who can read it are the choices above these, so they are not said again (145).
      facts: [["What goes", "Every commit of this project, from the first"], ["What it does", "Makes the repo with your own account, and makes it this project's remote"], ["Can it come back", open ? "No. Anyone can copy it at once, and Cancel cannot take that back" : "Yes, while it is still running: Cancel removes the repo again"]],
    });
    return { shape: LEAVES, ...said("GitHub", false), lines: [], returnAnswers: false, startsOn: "Cancel", escape: "Cancel", turn: (chosen) => said(chosen["Where it goes"], chosen["Who can see it"] === "Public") };
  },
  18: (one) => ({ lines: [one.lines[0], one.lines[1].replace("What is sent: ", ""), "Nothing is sent before you choose."], startsOn: "the title", needsAll: true }),
  20: end(undefined, "grant"),
  23: end(undefined, "grant", "It is for every chat on this Mac, until the command changes."),
  24: end(undefined, "grant", "It is for every chat on this Mac, until the command changes."),
  34: (one) => ({
    lines: one.lines.map((line) => line.replace("Smart close first asks the chat to write its session record, and closes it once the record is saved.", "Saving a record first lets the chat write what it did.")),
    answers: one.answers.map((each) => (each.kind === "red" ? { ...each, words: "End now" } : each.kind === "main" ? { ...each, words: "Save a record, then end" } : each)), startsOn: "Save a record, then end",
  }),
  35: end("End now"),
  36: (one) => ({ answers: one.answers.map((each) => (each.kind === "red" ? { ...each, words: "End now, no report" } : each.kind === "main" ? { ...each, words: "Stop it, with a report" } : each)), fields: one.fields.map((field) => ({ ...field, sample: "Keep them working", choices: [...field.choices!].reverse() })), startsOn: "Cancel" }),
  37: { lists: [{ label: "What stops, 4 chats", rows: [{ text: "Make the basket survive a reload", says: "working" }, ...TASKS] }] },
  38: { lists: [{ label: under, rows: TASKS }] },
  39: (one) => ({ title: "Remove Address form from purlis?", answers: last(one, "Remove chat") }),
  40: (one) => ({ title: "End Address form and start a new conversation?", answers: last(one, "Start new conversation"), lines: more(one, `What was said so far is not in the new one. A turn it is on is lost. ${NONE}`) }),
  41: end(undefined, "main"),
  43: (one) => ({ answers: last(one, undefined, "grant"), lines: more(one, "Their commands can reach any host, except where the harness's own settings stop them. purlis's guards still check each command where the harness runs them: Codex does only once you trust them there. They are not a sandbox."), fields: READ.find((each) => each.row === 42)!.fields }),
  44: end(undefined, "main"),
  53: (one) => ({ title: "Discard this change while Make the basket survive a reload works?", lines: more(one, `The change is gone then. ${NONE}`) }),
  54: (one) => ({
    title: "checkout.ts has changed. Overwrite it?", lines: more(one, `What is on disk now is lost. ${NONE}`), startsOn: "Cancel", escape: "Cancel",
    answers: [{ words: "Cancel", kind: "way out" }, { words: "Reload", kind: "plain" }, { ...one.answers.at(-1)!, words: "Overwrite the newer file" }],
  }),
  55: end(undefined, undefined, "If one of these files was edited since, by you or a chat, purlis changes none of them and says which.", NONE),
  63: (one) => ({
    fields: one.fields.filter((field) => field.label !== "Live"),
    secondStep: { title: "checkout-flow is made", lines: ["It is only on this Mac until you publish it."], lists: [], fields: [], answers: [{ words: "Done", kind: "way out" }, { words: "Publish…", kind: "plain" }], startsOn: "Done", escape: "Done", returnAnswers: false },
  }),
  66: (one) => ({
    shape: LEAVES, title: "Publish checkout-flow to the team's repo?", answers: last(one, "Publish it", "leaves"),
    facts: [["What goes", "Its charter, memory and todos, now and at every save"], ["Where to", "forge.example.com/lantern/lantern"], ["Who can read it", "Everyone. That repo is public: anyone can read what is pushed to it"], ["Can it come back", "No. The repo's history keeps what was pushed"]],
    lines: [], lists: [...one.lists, { label: "The save also takes 3 other files", rows: [{ text: "purlis.toml" }, { text: "personas/builder/persona.md" }, { text: "workspaces/search-rewrite/todos.md" }] }],
  }),
  67: (one) => ({
    refusal: "Not deleted: storefront has uncommitted changes, and web-shop has 2 commits that were not pushed.",
    secondStep: one.secondStep && { ...one.secondStep, title: "Delete search-rewrite and the work in it?", lines: ["It was not deleted: work in it is nowhere else. Commit and push it first, or delete it with the workspace. There is no undo."], answers: last(one.secondStep, "Delete it and the work in 2 repos") },
  }),
  70: (one) => ({ shape: LEAVES, answers: last(one, undefined, "leaves"), facts: [["What goes", "3 commits of rename-the-column"], ["Where to", "main in storefront"]] }),
  73: (one) => ({ shape: LEAVES, title: "Push 2 repos and open their requests?", answers: last(one, "Push 2 repos", "leaves") }),
  74: (one) => ({ shape: LEAVES, title: "Merge request 12 into main?", answers: last(one, "Merge into main", "leaves") }),
  75: (one) => ({ shape: LEAVES, answers: last(one, undefined, "leaves") }),
  76: (one) => ({
    shape: LEAVES, title: "Save 3 and push 2?", answers: last(one, "Save 3, push 2", "leaves"),
    lists: one.lists.map((list) => ({ ...list, rows: list.rows.map((row, at) => ({ ...row, files: [["purlis.toml", "personas/builder/persona.md", "personas/builder/memory.md", "workspaces/checkout-flow/workspace.md", "workspaces/checkout-flow/todos.md", "workspaces/search-rewrite/todos.md"], ["src/basket/keep.ts", "src/basket/keep.test.ts", "docs/basket.md"], []][at] })) })),
  }),
  82: (one) => ({ answers: last(one, undefined, "grant"), returnAnswers: false }),
  84: end(undefined, undefined, NONE), 85: end(undefined, undefined, NONE),
  86: end("Remove identity", undefined, NONE), 87: end("Remove access"),
  95: end("Delete LANTERN_API_KEY"),
  96: (one) => ({ title: "Let chats fill APP_PASSWORD as an ordinary password?", answers: last(one, "Allow it") }),
  97: (one) => ({ lines: more(one, "This sets the persona's vault."), answers: last(one, "Add the line and the vault", "grant"), returnAnswers: false }),
  99: (one) => ({ secondStep: one.secondStep && { ...one.secondStep, answers: last(one.secondStep, "The keys match: add pool", "grant"), returnAnswers: false } }),
  101: (one) => ({ answers: one.answers.map((each) => (each.words === "Forget it here" ? { ...each, kind: "plain" as const } : each)).sort((a, b) => Number(a.kind === "red") - Number(b.kind === "red")) }),
  104: (one) => ({
    title: "Give harbour a new runner?", lines: ["New chats start on it. Running chats stay on the old one until they end."], answers: last(one, "Replace the runner"),
    lists: [{ label: "What to know", rows: [
      { text: "If the old runner stops first, its chats end with it", says: "purlis keeps it until you bring their conversations back or discard them in Devices." },
      { text: "Sign-ins may be asked again", says: "claude and codex move once nothing on the old runner is left. Only one runner holds a sign-in at a time. If a chat ran without the sandbox, they don't move." },
      { text: "What chats left on the old runner goes when the last one ends", says: "Until then both runners use this machine." },
    ] }],
  }),
  109: (one) => ({ title: "Remove runner harbour-2 and the work on it?", answers: last(one, "Remove runner"), lines: ["Its container and home are removed from your Docker, with any conversation there not yet brought back.", ...one.lines] }),
  110: (one) => ({ shape: "Form", answers: last(one, "Give harbour the token", "grant"), returnAnswers: false }),
  112: (one) => ({ answers: one.answers.slice(0, 1), comesNext: true, subtitle: one.subtitle?.replace("Inbox", "asks"), secondStep: one.secondStep && { ...one.secondStep, subtitle: one.secondStep.subtitle?.replace("Inbox", "asks") } }),
  115: end(undefined, undefined, NONE),
  118: end(undefined, undefined, `Memory that is not committed yet is lost for good. ${NONE}`),
  116: { refusal: "There is a persona writer already. Choose another name, or open that one to change it." },
  120: (one) => ({ after: one.lines, lines: [] }),
  127: end("Delete skill"),
  133: { startsOn: "Cancel" },
  136: { title: "Resume the grade of release-notes, for at most 200,000 tokens?" },
  143: end("Replace the theme", undefined, NONE),
  144: (one) => ({ title: "Kept for you. Use it for everyone in checkout-flow too?", answers: last(one, "Use it for everyone"), returnAnswers: false }),
};
export const MODALS: Modal[] = (READ as unknown as Modal[]).map((one) => { const fix = FIXES[one.row]; return fix ? { ...one, ...(typeof fix === "function" ? fix(one) : fix) } : one; });
/** Those the attack changed, for the page that shows them all. */
export const MENDED = new Set(Object.keys(FIXES).map(Number));
export type { WasListed };
