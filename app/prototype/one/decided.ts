// PROTOTYPE (#10909), throwaway: never merged. What the maintainer has decided, in plain words, each with
// the way to it. The list is `work/world-class-ui/decided.md`'s; where the two differ, that file is right.
import { frontOf, get, showEnd } from "../whole/store";
import { openAsks } from "../notices/Hand";
import { add, make, put, q } from "../notices/queue";
import { put as putSettings } from "../settings/state";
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

export type Line = { says: string; show?: () => void; /** What of it is not built, or cannot be seen here. */ not?: string };
/** Made by one/decided-make.py from decided.md. Never written by hand. */
export const DECIDED: { title: string; lines: Line[] }[] = [
  { title: "The work itself", lines: [
    { says: "Order of weight: experience, performance, smoothness, protection." },
    { says: "Performance, smoothness and no shifts are a part of their own, protected against getting worse." },
    { says: "The shared artifact is always kept up to date with each LOOK." },
    { says: "Every modal of the app stands in the prototype." },
    { says: "Build 77 is good: gliding switches, no outline in the editor, one tree, a chat elsewhere in sight." },
    { says: "What today's app does stays, unless a line here says otherwise; a row that returns names the moment it serves." },
    { says: "What returns has four homes: a menu, ⌘K, the chat's card, the head's second line while it lasts. Never a new sign." },
    { says: "The new window is built part by part inside today's; only the frame is a second one, behind a development switch, turned on with the new pane head." },
    { says: "Prototype code is never carried over; the layout file's version is not raised by a slice; each slice lists the lost rows it brings back." },
    { says: "Not in the core yet: tokens of a turn, a repeated step, a log of your own acts, words sent with Resume, who wrote last. Their place stays empty until then." },
    { says: "No design rests on a number whose page was not read." },
    { says: "Later, tickets of their own: #11093, #11094, #11095." },
  ] },
  { title: "Frame", lines: [
    { says: "One frame, one line between panes.", show: at(".w-panes") },
    { says: "One bar for projects and views." },
    { says: "One icon for all projects, topmost in the left rail, filled with its colour, no border.", show: at(".w-project-now") },
    { says: "A press on it opens a vertical group of icons in the rail, with a most and \"show more\"." },
    { says: "It shows a hand, without a number, when another project waits; its letter never moves." },
    { says: "The workspace switcher has the list of all, and pins." },
    { says: "A workspace's chip shows a hand where something waits and no sign for work; the list of all says \"13 at work\"." },
    { says: "Accent: the workspace's colour, menus included.", show: at(".w-ws[aria-current]") },
    { says: "High contrast keeps each workspace's own hue." },
    { says: "Side column in two parts, the second in the lower third; with no room it folds to its title line.", show: view("left", "repos", ".w-side .w-shelf") },
    { says: "Icons stand at the end where their view opens; the lower ones at the bottom of the rail, both sides, and they do not move when the lower part is resized or folded.", show: at('.w-joined .w-end[data-part="low"]') },
    { says: "The line above the lower part runs over the content only." },
    { says: "Rail, side and lower part have one ground." },
    { says: "What gives way in a small window, in order: extra width, one side (the left while Asks stands right), the other side, panes without the keyboard. The work is what a person looks at. The hand stays in sight." },
    { says: "The work keeps 480 px, a chat's name 96, Asks 260." },
    { says: "Each workspace keeps its folds, its place and every scroll." },
    { says: "An update never moves a pane." },
    { says: "Light: front and dialogs white, desk grey." },
    { says: "Custom themes made on Purlis Classic keep what they name and take the new shapes.", not: "Not to be seen here: only the app can prove it.", show: inSettings("you.theme", ".r2-themes") },
  ] },
  { title: "Chats", lines: [
    { says: "One line as the head; find on press.", show: view("left", "chats", '[data-view="chats"] .w-head') },
    { says: "Rows 36 px, squares 16, comfortable; more room inside a row; the border never touches the text." },
    { says: "Selected: the pane's own piece (C); its edge has 3 to 1.", show: view("left", "chats", '[data-view="chats"] [aria-current="true"]', '[data-view="chats"] [role="row"]') },
    { says: "State marks stand beside the letters.", show: view("left", "chats", '[data-view="chats"] .calm-mark') },
    { says: "Working is the open ring, and it spins wherever a chat works.", show: view("left", "chats", '[data-view="chats"] .working') },
    { says: "A ring means \"working\" and nothing else." },
    { says: "Tree lines darker and neutral; files and repos have the lines of the chats, from one shared part." },
    { says: "A cut name shows whole on its own row after about 0.7 s." },
    { says: "A sign of waiting stands on whatever hides the one that waits." },
    { says: "Finished and ended are one state, \"Finished\", unless the program is gone." },
    { says: "Whoever wrote last gets the \"to read\"." },
    { says: "A finished chat takes words at once; words typed to an ended one are kept, with \"Resume and send\"." },
    { says: "A working chat shows how long and how much its turn used, and \"Same step again\" in a circle." },
    { says: "A chat is named from its first words; a name a person gave is never changed by a machine." },
    { says: "A chat starts in any repo, and says where it works." },
    { says: "The + in Chats and ⌘N open \"Start a chat\", filled with the last choices." },
    { says: "From \"Open a folder\" to a working agent: the picker, the first words, no name asked for. A chat without code says so at its prompt." },
    { says: "An opened folder that is a repo is added by itself. After the yes that says so; none unasked where there are several.", not: "Said on the page. Not to be seen here: only the app can prove it." },
    { says: "A chat of another workspace: a press shows it here, \"Open in\" and the workspace's name goes over. The other rules are in elsewhere-rules.md." },
    { says: "Ending, closing or clearing a chat never removes a folder that holds unsaved work.", not: "Not to be seen here: only the app can prove it." },
    { says: "\"Hand to…\" moves a chat to another persona; branch, repo and file have menus." },
    { says: "Above 100 chats only rows in sight are drawn; above 12 projects or 8 workspaces the rest is a list with a field, and it shows where something waits.", not: "Built for Chats only." },
  ] },
  { title: "Tabs and panes", lines: [
    { says: "Tabs join their content (C).", show: at(".w-tab[data-on]") },
    { says: "\"More\" and + are part of the strip: equal heights and distances." },
    { says: "The strip's + opens an empty tab and starts nothing by itself; typing there starts a chat." },
    { says: "Tabs share the room: 280 px at most, 90 at least, then they go into \"more\"; its list has a field from 12 hidden tabs on. The front tab's other panes are \"+2\", with a hand if one needs you." },
    { says: "The strip has one width whatever is in front; above 12 tabs the rest is a list." },
    { says: "A chat's tab begins with a square, a persona's with its lettered square, a thing's with a bare drawing. Persona, others" },
    { says: "A tab's menu has \"Move left\" and \"Move right\"." },
    { says: "Pane head: name and what the chat does.", show: at(".w-pane[data-front] .w-pane-head") },
    { says: "Buttons in the front pane's head, others on hover, with their room kept." },
    { says: "Context and cache come back without overloading: a short level bar with its figure, the rest in the card." },
    { says: "\"3 files\" only when the chat changed something since you last looked; one press shows the changes." },
    { says: "A foot stands only where purlis itself takes your words: finished work and an ended chat." },
    { says: "Finished work opens on the change, one honest sentence above. The page is liked by M; the way C is" },
    { says: "Where nothing changed, or the program is gone, the last screen stays and the prompt's place says what happened, what became of the work and the next step. No bands.", show: () => { work(); const id = frontOf(get()); if (id && !id.startsWith("page:")) restAs(id, "host-turn"); point(".w-rests"); } },
    { says: "After a stop, one line says what stays done." },
    { says: "What brings a chat to the front brings the keyboard, and its pane shows it at the edge." },
    { says: "The code editor has no outline." },
  ] },
  { title: "Asks, Log, Notices", lines: [
    { says: "Hand = Asks, bell = Notices only, a log's icon = Log. One icon, one meaning.", show: at(".w-hand") },
    { says: "Three views: Asks, Log, Notices.", show: () => { work(); openAsks("project"); point('[aria-label="Right views"] .w-end'); } },
    { says: "The hand hops three times, then is still and lit; it says at most 9+.", show: () => { work(); put({ hops: q().hops + 1 }); point(".w-hand"); } },
    { says: "It hops again after 5, 10, 20 and 40 minutes, then hourly: one clock, counted from the oldest open ask." },
    { says: "The hand has one colour, and it is not red." },
    { says: "In view / Workspace / Project fill the whole width." },
    { says: "The ask card: four short lines, one shape for every kind (A)." },
    { says: "The urgent and the first three are open, the rest are rows.", show: () => { work(); openAsks("project"); point('[data-view="asks"] .n-asks'); } },
    { says: "Order: running out, heavy, what holds most, oldest. The list stands still while a hand is in it, and what arrives is said on one line at the top." },
    { says: "Above 20 asks only those in sight are drawn.", not: "Half: the browser skips painting. For the app." },
    { says: "An ask from another workspace names it." },
    { says: "The floating line in a pane is good.", show: ask("question", ".n-line") },
    { says: "After an answer the keyboard goes to the next ask, never onto one of its answers. If an ask goes away unanswered, it goes to the text." },
    { says: "⌘⇧I goes to Asks. Only from an ask, with nothing typed there, it goes on to the next one, in the view the person chose, then back to the terminal." },
    { says: "A push takes two presses: view, then push.", show: ask("ci6", ".n-line") },
    { says: "An edit in the chat's own folder, sandbox on, does not ask, once a test proves that the sandbox holds.", not: "A scene under Try. Not to be seen here: only the app can prove it." },
    { says: "\"Allow for this task and its children\": an answer of its own, for a host, a site or a project folder, with one list and one Revoke." },
    { says: "One page, \"Allowed\", holds everything allowed, each with Revoke.", show: inSettings("you.allowed", ".sf-page") },
    { says: "A yes counts when its words, numbers and place stood in sight, uncovered, for 1.5 s. A change, a move or a hidden window starts the time again; lines once read stay read. Never under the pointer. The next ask opens by itself below the hand, so its time starts early." },
    { says: "Until then the yes has its own ground, weaker, without a countdown." },
    { says: "The guard belongs to the button that draws a yes: no guard, no yes." },
    { says: "A refused key stays refused until it is let go; a refusal says what is missing." },
    { says: "An ask with a time can be given more where purlis holds the limit.", not: "Ended by a line further down: the time belongs to the agent's program." },
    { says: "Commands, hosts and paths are drawn raw; hidden or look-alike letters are marked." },
    { says: "A yes never covers something behind \"2 more\"; no file's or host's name is folded into a number where the yes stands." },
    { says: "A plan grants nothing and asks nothing.", not: "Not to be seen here: only the app can prove it." },
    { says: "On a first opening purlis's strict rules hold and no policy ask comes; the edit rule above holds there too. Loosening is offered later, its result first.", not: "Not to be seen here: only the app can prove it." },
    { says: "What comes by itself stands in one queue, at most two before the first chat works." },
    { says: "Refused: a model's yes as the default; a model that ranks who needs you; the chat in front jumping to the top." },
  ] },
  { title: "Dialogs and Settings", lines: [
    { says: "Settings: version C. You / Project / Workspace first, the filter inside the search field. Not as a centred page.", show: inSettings("project.general", ".sf-page .sf-group") },
    { says: "All dialogs come from seven shapes; one stays only where something is lost, granted or filled in." },
    { says: "A safety question is never weaker than today: no fact of it goes, a grant never looks like the main answer and never goes by Return." },
    { says: "The trust page shows all it allows and opens at its top." },
    { says: "Stop ends what a chat does now, End ends its program. After \"Stop 11\" nothing starts again by itself: \"Let chats start\" only allows it, as in today's app (ADR 0071).", not: "Drawn. Not to be seen here: only the app can prove it." },
    { says: "\"Stop 11\" asks, with its list. \"End a chat\" starts on Cancel while a turn runs. Ending a tree covers every workspace. Removing a pool or a runner asks before anything goes, and a second time where conversations may be lost, as ruled in the app (D-4860-1)." },
    { says: "While a dialog is up the window's keys do nothing; what scrolls can be reached by the keyboard; afterwards the keyboard is not put into an agent's terminal by itself." },
    { says: "Every dialog opens from its real place." },
  ] },
  { title: "Words", lines: [
    { says: "One event has one face and one word; one act has one name: Stop, End, Remove, Delete." },
    { says: "Red is only for what is lost; what leaves the Mac has a look of its own; a mark that asks for nothing has no colour." },
    { says: "What was done speaks where it was done, with Undo until the next act, then in Log. After a minute its line goes, ⌘Z still takes the act back; never while a text field or a terminal has the keyboard." },
    { says: "What a person typed is never lost." },
    { says: "The window never shows command-line words." },
    { says: "\"Always…\" is \"Allow for…\" where its menu has answers that end." },
    { says: "A new workspace stays on this Mac; sharing it is called only \"Publish\"." },
    { says: "Changes says where the work is kept and what the next step is." },
    { says: "What the eye sees on an ask, a voice hears word for word, how long the yes holds above all." },
    { says: "F6 belongs to the program in the terminal; ⌃Tab leaves it." },
    { says: "An act of today's app keeps its key and its row in ⌘K until a line here takes it away." },
    { says: "⌘P finds files and projects, the last project first; ⌘K finds acts and the chats of every project, tells twins apart and says how many more there are." },
    { says: "The app's own list of keys is the only one." },
  ] },
  { title: "Motion", lines: [
    { says: "No card opens by hover, anywhere." },
    { says: "Every switch glides; a tab has a short transition." },
    { says: "Motion is 100, 150 or 200 ms, the tab 150; the switch itself is at once." },
    { says: "What stays the same does not fade." },
    { says: "A busy sign that has been shown stays at least 1 s. It never holds back the result." },
    { says: "Tooltips are neutral and little seen., wish; how" },
  ] },
  { title: "Speed", lines: [
    { says: "A press shows in the next frame, a yes only when it is done.", not: "Not to be seen here: only the app can prove it." },
    { says: "One change draws one row; only rows in sight are drawn.", not: "Half: every part listens to the whole state here. For the app." },
    { says: "Terminal text is laid out once per resize, 100 ms after the last move.", not: "For the app." },
    { says: "Nothing is drawn with the measure of the frame before; a hand replaces the workspace's square, so that nothing shifts." },
    { says: "Protected by counts (boxes moved, nodes changed, parts drawn), not times; times belong to the benchmark Mac, the feel to a person." },
    { says: "Not taken: WebGL terminals, hidden panes in Activity, a sync engine, skeletons, content-visibility for lists." },
  ] },
  { title: "Answered by the maintainer", lines: [
    { says: "Rows: 36 px, and 52 only where a second line says something." },
    { says: "Remarks on lines come from the start, with finished work (#11093)." },
    { says: "The working ring stands on the persona square everywhere, also in finished work." },
    { says: "Letters in the small squares: 12 px." },
    { says: "Themes made on Classic: no old colours carried over. \"We can remove old themes... go maximum idiomatically, because all current users are internal, my developers.\" So Classic goes with no code for its old look; a theme that named its own colours keeps those, all else is the new purlis.", not: "Not to be seen here: only the app can prove it." },
    { says: "Command J folds the lower part of the side you are in. F6 belongs to the program in the terminal. Layout is remembered for the project. Greatest text 24 px. The one lower Panel is removed, no switch." },
    { says: "The 2 px foot in a project's colour: closed, gone with the one icon." },
    { says: "A command of several lines gets no Allow, as today." },
    { says: "A notification: numbers only, one for each absence (ADR 0121 changes)." },
    { says: "The foot's Stop asks first; \"Stop everything\" beside it works at once." },
    { says: "A press on a chat in the list shows it in the tab in front." },
    { says: "Finished work: C, the change first." },
    { says: "A folder without a repo: the chat works in it, \"Keep versions\" makes it a repo." },
    { says: "At about 1024 px one side column folds by itself." },
    { says: "The hand: one clock, counted from the oldest ask, not one for each ask. It still hops three times at each of its times (at once, 5, 10, 20, 40 minutes, then hourly), as the maintainer decided before." },
    { says: "Hold Command shows the keys: a trial under Try, judged when seen." },
    { says: "A stable release just before the build of the new window starts; the maintainer makes it.", not: "Not for this page." },
    { says: "Today's app (#11035): \"Too soon. Read it, then press again.\" is approved." },
  ] },
  { title: "Ruled after a second look", lines: [
    { says: "Words: Stop ends the turn, End ends the program. \"Interrupt\" goes. Stopping a tree says \"stops\". \"There is no undo\" stands only where there is none." },
    { says: "An ask with a time can not be given more: the time belongs to the agent's program. A late answer still counts, and the ask says so. The page's sentence on more time goes." },
    { says: "Headings in Asks come by themselves from 9 on, fixed when the list opens." },
    { says: "Drawing only what is in sight is for the app: Chats from 100, asks from 20. The prototype may let the browser skip. The terminal lays its text out once, after the drag ends: for the app as well.", not: "For the app." },
    { says: "Money and tokens of a turn: empty until known. The prototype marks its numbers as invented.", not: "The numbers here are invented." },
    { says: "Reading times stand in one table, each with its reason. A yes: 1.5 s, everywhere, in words too." },
    { says: "Kept, though nobody had decided it: ⌘Z in the window; Return waits in a new dialog, Cancel never does; a first Enter that comes with a move into a terminal is not typed, every other one is; the keyboard passes over asks that need a second yes; \"3rd time in this chat\"; \"Tell it why\" after a No; \"While you were away\" after 30 minutes; the workspace's colour steps back where it is close to the colour of a state; F2 as in the app; ⌘1 to ⌘9 for pins; urgent asks show in every view." },
    { says: "Taken out: the hand's dip when an ask goes (only something new moves it); a card that opens when the pointer rests on the level bar (M: no card by hover; a press opens it)." },
  ] },
  { title: "Ruled after what the app must prove", lines: [
    { says: "Work that is nowhere else is named before anything removes it, in every act, by one rule: also branches never pushed, stashes, commits on no branch. A fault of today's app: #11201, being mended.", not: "Not built yet: the next round." },
    { says: "A theme that builds on the old look is not refused: the old name leads to the new look, the colours it named stay. (Refused whole today; with \"no old colours carried over\".)" },
    { says: "Rules on a first opening: the page says what is truly in force. Today that is \"watch\": most rules only write down. Whether new projects start stricter changes the app for everybody: FOR THE MAINTAINER, not decided here.", not: "Not decided." },
    { says: "Before the new window is built three tests stand in today's app: the table of everything that removes work; what the first chat of a project really starts with; \"Let chats start\" starts nothing.", not: "For the app." },
    { says: "Six promises more for the requirements: typed words survive a killed window; the core holds the 1.5 s, not only the window; Undo gives the exact state back or is not offered; a late answer counts for its own ask only; a notification carries numbers only; a plain folder's earlier versions can come back.", not: "Not to be seen here: only the app can prove it." },
  ] },
  { title: "Ruled after attack 33", lines: [
    { says: "Before a folder is opened, the page says what leaves this Mac and to whom. I found no such plain sentence in today's app by search; a ticket of its own." },
    { says: "Opening or making a project never closes another." },
    { says: "Finished work never says anything its chat did not do or say. One source for both." },
  ] },
  { title: "Ruled after leaders/drawing-cost.md", lines: [
    { says: "The look moves into the app, the prototype's code does not. Each part is built on the app's own stores, handles and beats." },
    { says: "Nothing runs at rest: three seconds of rest with Asks open ask the page nothing; hidden, nothing wakes." },
    { says: "The five counting tests come before the new window, red ones with today's number written down." },
  ] },
  { title: "Ruled after attack 34", lines: [
    { says: "What runs out is seen from everywhere: the hand shows the time in place of the number while the ask itself is out of sight." },
    { says: "No ask is ever called safe. The list of commands that warn can not be whole; no warning means only \"nothing known\"." },
  ] },
  { title: "Ruled after attack 35", lines: [
    { says: "Five shared parts carry the window: row, button, field, persona square, heading with its quiet line. Nothing is drawn by hand beside them, and a lint holds it. M in spirit, m in the numbers" },
    { says: "Every act that gives a right waits the same way and is seen to wait, in Asks, Settings and dialogs." },
  ] },
  { title: "Ruled after leaders/the-road.md", lines: [
    { says: "A way back stays: the old frame is kept 14 days after the turn, and the choice stands where people can reach it (Settings, You, Previews), not in development builds only. Replaces \"behind a development switch\" above. m, FOR THE MAINTAINER'S WORD" },
    { says: "Nothing of the new look begins before one real page, built from the app's own parts, looks like the prototype." },
    { says: "Who says \"turn\": the maintainer, after days of real work in it. No date is set by us." },
    { says: "The hand is as wide as its number; time grows it into empty room. Replaces \"one width for both\"." },
  ] },
];
