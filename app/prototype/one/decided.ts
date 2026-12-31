// PROTOTYPE (#10909), throwaway: never merged. What the maintainer has decided, in plain words, each with
// the way to it. The list is `work/world-class-ui/decided.md`'s; where the two differ, that file is right.
import { frontOf, get, set, showEnd } from "../whole/store";
import { openAsks } from "../notices/Hand";
import { add, make, put, q } from "../notices/queue";
import { put as putSettings } from "../settings/state";
import { openPage } from "../whole/pages";
import { restAs } from "../whole/rests";
import { openSettings } from "./joint";

/** A frame round the first of these that is in sight, once it is there. */
export function point(...css: string[]) {
  let tries = 0;
  const go = () => {
    const found = css.map((one) => [...document.querySelectorAll<HTMLElement>(one)].find((el) => el.getBoundingClientRect().width > 0)).find(Boolean);
    if (!found) { if (++tries < 20) setTimeout(go, 100); return; }
    found.scrollIntoView({ block: "nearest" });
    const at = found.getBoundingClientRect();
    const frame = document.createElement("div");
    frame.className = "one-point";
    frame.setAttribute("aria-hidden", "true");
    frame.style.cssText = `left:${at.left - 5}px;top:${at.top - 5}px;width:${at.width + 4}px;height:${at.height + 4}px`;
    document.querySelectorAll(".one-point").forEach((one) => one.remove());
    document.body.append(frame);
    setTimeout(() => frame.remove(), 3300);
  };
  setTimeout(go, 250);
}
const work = () => putSettings({ open: false });
const at = (...css: string[]) => () => { work(); point(...css); };
const view = (side: "left" | "right", id: string, ...css: string[]) => () => { work(); showEnd(side, id); point(...css); };
const inSettings = (page: string, ...css: string[]) => () => { openSettings(page); point(...css); };
/** Brings one of the kind into the pane in front, unless it is there. */
const ask = (card: string, ...css: string[]) => () => {
  work();
  const id = frontOf(get());
  put({ folded: [] });
  if (id && !q().asks.some((one) => one.chat === id && one.id.startsWith(card))) add(make(card, id));
  point(...css);
};

export type Line = { says: string; show?: () => void };
export const DECIDED: { title: string; lines: Line[] }[] = [
  { title: "How to read this page", lines: [
    { says: "Where this page lacks something the app already does well, the app's behaviour is what the design means. It is no finding." },
    { says: "A terminal here is a picture. The app's has a mode for screen readers." },
  ] },
  { title: "Keys", lines: [
    { says: "The app's own keys, all of them. On a Mac only ⌘ is the window's: ⌃K and ⌃J stay the terminal's." },
    { says: "⌘⇧I goes from ask to ask in the view you chose, then to the line that says how many wait beside it, then back to the terminal.", show: () => { work(); openAsks(); point('[data-view="asks"] .n-asks'); } },
    { says: "Whatever brings a chat to the front brings the keyboard into its terminal." },
    { says: "F6 goes to every region and pane, and belongs to the program while a terminal has the keyboard. Tab stops once in each, and the arrows go inside." },
    { says: "⌘J folds the lower part of the side you are in." },
  ] },
  { title: "The window", lines: [
    { says: "One frame round the work, and one line between two panes.", show: at(".w-panes") },
    { says: "The project you are in is the first icon, filled with its colour. Pressed, it opens every project. A small hand on it says that another project waits.", show: at(".w-project-now") },
    { says: "The head of Chats is one line. Find comes when it is pressed.", show: view("left", "chats", '[data-view="chats"] .w-head') },
    { says: "A side column has two parts. The second takes the lower third, and folds to its title when there is no room.", show: view("left", "repos", ".w-side .w-shelf") },
    { says: "The icons of the lower part stand at the foot of the rail, on both sides, and never move when it is dragged or folded. The line above the lower part stops at the rail.", show: at('.w-joined .w-end[data-part="low"]') },
    { says: "The line above the lower part is pulled up and down, folded too. Each side and each workspace keeps its height.", show: at('.w-side .w-handle[data-at="low"]') },
    { says: "A pane's head says the chat's name and what it does. Its buttons are in the pane in front, and on hover in the others.", show: at(".w-pane[data-front] .w-pane-head") },
    { says: "A press on a chat in the list shows it in the tab in front. One that is open already is gone to; a split, a pinned tab and a page stay as they are.", show: view("left", "chats", '[data-view="chats"] [role="row"]') },
    { says: "The layout is remembered for the project: its views, widths and folds. At about 1024 px one side column folds by itself." },
    { says: "A press on a chat of another workspace shows it here, with its place in the head. Open in that workspace is in its menu.", show: view("left", "chats", '[data-view="chats"] [data-place]', '[data-view="chats"] [role="row"]') },
    { says: "The accent is the workspace's colour.", show: at(".w-ws[aria-current]") },
    { says: "What is selected is a piece of the pane. Rows are 36 px, and 52 only where a second line says something. Persona squares are 16 px, their letters 12.", show: view("left", "chats", '[data-view="chats"] [aria-current="true"]', '[data-view="chats"] [role="row"]') },
    { says: "A chat that works has an open ring that turns, everywhere, all in step. One that waits for another has an hourglass that stands still.", show: view("left", "chats", '[data-view="chats"] .working') },
    { says: "A tab is its pane's head: the name over what it does.", show: at(".w-tab[data-on]") },
    { says: "Nothing opens by hover. A cut name is shown whole on its own row after a rest.", show: view("left", "chats", '[data-view="chats"] [role="row"]') },
    { says: "A chat's state stands beside its letters, never over them.", show: view("left", "chats", '[data-view="chats"] .calm-mark') },
  ] },
  { title: "Icons", lines: [
    { says: "The hand is Asks, and it says 9+ at most.", show: at(".w-hand") },
    { says: "The bell is Notices, and nothing else.", show: view("right", "notices", '[data-view-icon="notices"]') },
    { says: "The clock running back is the Log. It was called Updates.", show: view("right", "updates", '[data-view-icon="updates"]') },
  ] },
  { title: "Asks and notices", lines: [
    { says: "The hand gives one signal, for the oldest ask: three small hops, then it is still and lit.", show: () => { work(); add(make("question", frontOf(get()) ?? null)); put({ hops: q().hops + 1 }); point(".w-hand"); } },
    { says: "Three views: Asks, Log and Notices.", show: () => { work(); openAsks("project"); point('[aria-label="Right views"] .w-end') } },
    { says: "An ask floats over its own pane as one line.", show: ask("question", ".n-line") },
    { says: "A yes belongs to what you saw: its words, numbers and place have to stand in sight for 1.5 s. If any of them changes, or the window was hidden, the time starts again. Until it counts it is drawn quieter." },
    { says: "What a chat wants to run or reach is drawn as it is: every quote, line end and hidden letter." },
    { says: "A command of several lines gets no Allow." },
    { says: "A refusal is said in the asker's line, and moves nothing." },
    { says: "Stop at the foot asks first. Stop everything beside it works at once." },
    { says: "A notification says numbers only, and there is one for each absence." },
    { says: "Finished work opens on the change, with one honest sentence above it. Remarks on its lines go back to the chat as one message." },
    { says: "A folder without a repo: the chat works in it, and purlis keeps versions in its own place, never in the folder." },
    { says: "A push takes two presses: see the changes, then push.", show: ask("ci6", ".n-line") },
    { says: "What is urgent and the first three asks are open. The rest are rows.", show: () => { work(); openAsks("project"); point('[data-view="asks"] .n-asks') } },
    { says: "An ask nobody answers makes the hand hop again after 5, 10, 20 and 40 minutes, then each hour.", show: () => { work(); put({ hops: q().hops + 1 }); point(".w-hand"); } },
    { says: "After an answer the keyboard goes to the next ask, never onto one of its answers, and it passes over what needs a second yes.", show: () => { work(); openAsks("project"); point('[data-view="asks"] .n-asks') } },
    { says: "A busy sign that was shown stays at least a second." },
  ] },
  { title: "Panes that are no chat, and bad days", lines: [
    { says: "A chat's tab and a persona's begin with a lettered square, a thing's with a bare drawing.", show: () => { work(); openPage("file", "src/basket/keep.ts"); point(".w-tab[data-on]"); } },
    { says: "No pane has a foot. The head's second line holds the one fact, \"No sandbox\" and Undo.", show: at(".w-pane[data-front] .w-pane-head") },
    { says: "Where a chat cannot take words, its prompt's place says what happened, what became of the work and the one next step.", show: () => { work(); const id = frontOf(get()); if (id && !id.startsWith("page:")) restAs(id, "host-turn"); point(".w-rests"); } },
  ] },
  { title: "One set of values", lines: [
    { says: "Distances 4, 8, 12, 16, 24. Text 12, 13, 15, 18. Corners 4, 6, 8, 12. Icons 16 and 12. Times 100, 150, 200 ms." },
    { says: "One accent everywhere, and high contrast keeps each workspace's own colour." },
    { says: "An ask that runs out stands first.", show: view("right", "asks", '[data-view="asks"] .n-asks') },
  ] },
  { title: "Too much, too small", lines: [
    { says: "The work keeps at least 480 px. With Asks open the chats fold to their icons first, then Asks; with anything else on the right, the right column folds first. Panes fold last. The hand and its number stay." },
    { says: "A chat's name keeps at least 96 px: the time goes first, then the chevron, never the hand.", show: at('[data-view="chats"] [data-row]') },
    { says: "Above 100 chats only the rows in sight are drawn, and finding is by \u2318K." },
    { says: "Three levels are indented. A deeper row stands under the third, and a screen reader is told its level." },
    { says: "Above 12 tabs the rest stand in a list with states and a field." },
    { says: "Above 6 panes, or with a pane under 40 columns, panes fold and say how many." },
    { says: "Above 20 asks only those in sight are drawn. They are grouped by kind only when you ask for it, never by a number." },
    { says: "Above 12 projects or 8 workspaces: a list with a field, and a hand where something waits." },
  ] },
  { title: "Settings", lines: [
    { says: "The whole look of version C.", show: inSettings("project.general", ".sf-page .sf-group") },
    { says: "You, Project and Workspace come first, and the filter is inside the search field.", show: inSettings("project.general", ".sf-side") },
  ] },
  { title: "Themes", lines: [
    { says: "Purlis Classic is gone. A theme of your own keeps the colours it names itself, and all else is the new purlis.", show: inSettings("you.theme", ".r2-themes") },
  ] },
];
void set;
