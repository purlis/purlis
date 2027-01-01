// PROTOTYPE (#10909), throwaway: never merged. Where a modal of today's app belongs when it is no dialog (137, "BETTER"): a page in a
// tab, the palette's second step, a name typed where it stands, an act at once with Undo, or the one line of a pane.
import { VAULTS, STAGING } from "../whole/texts";
import { keepsBranch } from "./real";
import { useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { add, make } from "../notices/queue";
import { leaveFor, wayTo } from "../whole/first";
import { openPage } from "../whole/pages";
import { back, frontOf, get, openChat, say, set, showEnd, wsOf, type Place } from "../whole/store";
import { isDrawn, standAt } from "./wayback";
import { ownAct } from "./waits";
import { goTo, put as putSettings } from "../settings/state";
import { naming } from "../whole/things";
import { MODALS } from "./mends";
import { LINKS, way } from "./ways";
import { askFor } from "../whole/dialogs";

// ---- A name typed where it stands -----------------------------------------------------------------------------
type Typed = { css: string; label: string; value: string; taken?: string[]; done: (value: string) => void };
let typed: Typed | null = null;
const heard = new Set<() => void>();
const listen = (one: () => void) => { heard.add(one); return () => { heard.delete(one); }; };
const type = (to: Typed | null) => { typed = to; heard.forEach((one) => one()); };
/** Files that were made or renamed here: the invented tree itself never changes. */
let files: { renamed: Record<string, string>; made: string[] } = { renamed: {}, made: [] };
export const useFiles = () => useSyncExternalStore(listen, () => files);
const putFiles = (to: Partial<typeof files>) => { files = { ...files, ...to }; heard.forEach((one) => one()); };

/** The field stands over the name it changes, as wide as its row; what is refused is said under it, and the words stay. */
export function TypedIn() {
  const now = useSyncExternalStore(listen, () => typed);
  return now && <Field key={now.css + now.label} {...now} />;
}
const STOPS = 'button, a[href], input, textarea, [tabindex="0"]';
function stepFrom(from: HTMLElement, up: boolean) {
  const all = [...document.querySelectorAll<HTMLElement>(STOPS)].filter((one) => one.tabIndex >= 0 && one.getClientRects().length > 0 && !one.closest("[inert]")), own = from.tabIndex >= 0 ? from : all.find((one) => from.contains(one));
  const after = all.find((one) => !from.contains(one) && (from.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
  (up ? own : after ?? own)?.focus();
}
function Field({ css, label, value, taken = [], done }: Typed) {
  const [words, setWords] = useState(value), [wrong, setWrong] = useState("");
  const [at, setAt] = useState<{ left: number; top: number; width: number; height: number } | null>(null);
  const box = useRef<HTMLInputElement>(null), over = useRef(false), since = useRef(performance.now());
  useLayoutEffect(() => {
    const look = () => {
      const on = [...document.querySelectorAll<HTMLElement>(css)].find((one) => one.getBoundingClientRect().width > 0);
      if (!on) return setAt(null);
      const name = on.getBoundingClientRect(), row = (on.closest('[role="row"], tr, .w-tab') ?? on).getBoundingClientRect();
      return setAt({ left: name.left - 5, top: row.top + (row.height - 28) / 2, width: Math.max(140, row.right - name.left - 3), height: 28 });
    };
    look();
    const timer = setInterval(look, 150);
    return () => clearInterval(timer);
  }, [css]);
  const drawn = at !== null;
  useLayoutEffect(() => { const one = box.current; if (!drawn || !one) return; one.focus(); const dot = value.lastIndexOf("."); one.setSelectionRange(0, dot > 0 ? dot : value.length); }, [drawn, value]);
  const end = (keep: boolean) => {
    if (over.current) return;
    const said = words.trim();
    if (keep && said !== value) {
      if (said === "") return setWrong("Type a name. Escape keeps the old one.");
      if (taken.includes(said)) return setWrong(`'${said}' is already taken in this folder. Choose another name.`);
      done(said);
    }
    over.current = true;
    type(null);
  };
  if (!at) return null;
  return (
    <div className="hm-typed" style={{ left: at.left, top: at.top, inlineSize: at.width }}>
      <input ref={box} aria-label={label} aria-invalid={wrong !== "" || undefined} aria-describedby={wrong ? "hm-wrong" : undefined} value={words} spellCheck={false} dir="auto"
        onChange={(event) => { setWords(event.target.value); setWrong(""); }}
        onBlur={(event) => { const box = event.currentTarget; if (performance.now() - since.current < 1000 && !box.matches(":active") && words === value) return void setTimeout(() => box.focus()); if (wrong) { over.current = true; type(null); } else end(words.trim() !== ""); }}
        onKeyDown={(event) => { event.stopPropagation();
          // Tab keeps the name and goes on from where the name stands, not from the end of the window, where this field is drawn.
          if (event.key === "Tab") { event.preventDefault(); const from = document.querySelector<HTMLElement>(css)?.closest<HTMLElement>('[role="tab"], [role="row"], .w-tab, tr'); end(words.trim() !== ""); if (over.current && from) setTimeout(() => stepFrom(from, event.shiftKey), 60); return; }
          if (event.key !== "Enter" && event.key !== "Escape") return; event.preventDefault(); const place = css.match(/^(.*\[data-row="[^"]*"\])/)?.[1]; end(event.key === "Enter"); if (over.current && place) { let n = 0; const go = () => (isDrawn() || (n += 1) > 20 ? back() : void setTimeout(go, 50)); setTimeout(go, 60); } }} />
      {wrong && <p id="hm-wrong" role="alert">{wrong}</p>}
    </div>
  );
}
const NAME = ".calm-line-1";
export function renameChat(id: string, inTab = false) {
  const chat = get().chats[id];
  if (!chat || id.startsWith("page:")) return;
  type({
    css: inTab ? ".w-tab[data-on] .w-tab-name" : `[data-view="chats"] [data-row="${CSS.escape(id)}"] ${NAME}`, label: `New name of ${chat.name}`, value: chat.name,
    done: (name) => { const was = get().chats; set({ chats: { ...was, [id]: { ...was[id], name, began: was[id].began ?? was[id].name } } }); say(`Renamed to ${name}`, { chats: was }); },
  });
}
const row = (id: string) => `[data-view="explorer"] [data-row="${CSS.escape(id)}"] ${NAME}`;
export const renameFile = (id: string, name: string, beside: string[]) => type({
  css: row(id), label: `New name of ${name}`, value: name, taken: beside.filter((one) => one !== name),
  done: (to) => { putFiles({ renamed: { ...files.renamed, [id]: to } }); say(`Renamed to ${to}`, undefined, "explorer"); },
});
/** On the vault's own page, in its row. */
export const renameSecret = (id: string, name: string, beside: string[]) => type({
  css: `[data-secret="${CSS.escape(id)}"]`, label: `New name of ${name}`, value: name, taken: beside.filter((one) => one !== name),
  done: (to) => { const { it } = get(); set({ it: { ...it, names: { ...it.names, [id]: to } } }); say(`Renamed to ${to}`, { it }); },
});
naming.secret = renameSecret;
naming.file = (name) => { const on = [...document.querySelectorAll<HTMLElement>('[data-view="explorer"] [data-row]')].find((one) => one.dataset.row!.split("/").at(-1) === name); if (on) renameFile(on.dataset.row!, name, ["keep.ts", "keep.test.ts", "price.ts", "BasketLine.tsx"]); };
const NEW = "src/basket/ ";
/** A new row comes in the folder, and its name is typed there; no name, no row. */
export function newFile() {
  ownAct();
  putFiles({ made: [...files.made, NEW] });
  const drop = () => (ownAct(), putFiles({ made: files.made.filter((one) => one !== NEW) }));
  setTimeout(() => type({
    css: row(NEW), label: "File name", value: "", taken: ["keep.ts", "keep.test.ts", "price.ts", "BasketLine.tsx", ...files.made.map((one) => one.split("/").at(-1)!)],
    done: (to) => { standAt("explorer", `src/basket/${to}`); putFiles({ made: files.made.map((one) => (one === NEW ? `src/basket/${to}` : one)) }); say(`Made ${to} in src/basket`, undefined, "explorer"); },
  }), 60);
  // Left without a name: the row goes with the field.
  const timer = setInterval(() => { if (typed?.css === row(NEW)) return; clearInterval(timer); drop(); }, 300);
}
// F2 types a name where the keyboard is: a chat's row, a file's row, the open tab.
addEventListener("keydown", (event) => {
  if (event.key !== "F2" || !(event.target instanceof Element)) return;
  const on = event.target.closest<HTMLElement>('[role="row"][data-row], [data-row]'), id = on?.dataset.row, view = on?.closest<HTMLElement>("[data-view]")?.dataset.view;
  if (id && view === "chats") renameChat(id);
  else if (id && view === "explorer" && id.includes(".")) renameFile(id, id.split("/").at(-1)!, ["keep.ts", "keep.test.ts", "price.ts", "BasketLine.tsx"]);
  else { const front = frontOf(get()); if (!front || front.startsWith("page:")) return; renameChat(front, true); }
  event.preventDefault();
});

// ---- The palette's second step ---------------------------------------------------------------------------------
/** What is chosen from, by the row of the modal it was; one with no list takes what is typed. */
let picked = "keep.ts";
export const SECOND: Record<number, { ask: string; done: (picked: string) => string; typed?: (words: string) => string }> = {
  30: { ask: "Tracker key, such as LAN-12", done: (key) => `Linked to ${key}`, typed: (key) => `Link to ${key}` },
  31: { ask: "Use skill", done: (name) => `${name} is used in this chat` },
  32: { get ask() { return `Add ${picked} to which chat's context?`; }, done: (name) => `${picked} is in the context of ${name}` },
  60: { ask: "Links in this pane", done: (link) => `Opened ${link}` },
  90: { ask: "Open vault", done: () => "" },
};
export const second = (row: number) => set({ palette: true, among: row });
export function choicesOf(row: number): [string, string, () => void][] {
  const how = SECOND[row];
  // A link that asks, asks where it was chosen; the others open.
  if (row === 60) return LINKS.map(([text, says, asks]) => [text, says, () => (asks ? way.go(asks) : say(`Opened ${text}`))]);
  if (row === 32) { const s = get(); return s.order.map((id) => s.chats[id]).filter((one) => one.project === s.project && one.from === undefined && !one.id.startsWith("page:")).map((one) => [one.name.trim() || "No name", one.ws, () => say(how.done(one.name.trim() || "No name"))]); }
  return MODALS.find((one) => one.row === row)!.lists.flatMap((one) => one.rows).map((one) => [one.text, one.says ?? "", () => { if (row === 90) openPage("vault", one.text in VAULTS ? one.text : STAGING); else say(how.done(one.text)); }]);
}

// ---- Where each is -----------------------------------------------------------------------------------------------
const page = (row: number) => () => openPage("modal", String(row));
/** `row`: it goes from its list, and Undo puts it back. */
const undone = (says: string, on?: () => void, place: Place = "foot", row?: string) => () => { on?.(); setTimeout(() => { const { hidden } = get(); if (row) set({ hidden: [...hidden, row] }); say(says, row ? { hidden } : {}, place); }, on ? 400 : 0); };
const said = (says: string, on?: () => void, place?: Place) => () => { on?.(); setTimeout(() => say(says, undefined, place), on ? 400 : 0); };
const settled = (id: string) => () => goTo(id);
const skills = () => openPage("skills", "all");
const asks = (card: string, words: object) => () => { const s = get(), front = frontOf(s), id = front && !front.startsWith("page:") ? front : s.order.find((one) => s.chats[one].project === s.project && s.chats[one].from === undefined && !one.startsWith("page:")); if (id) add({ ...make(card, id), ...words }); };
const chatRow = () => { const s = get(), id = s.order.find((one) => s.chats[one].project === s.project && s.chats[one].from === undefined); if (!id) return; showEnd("left", "chats"); setTimeout(() => renameChat(id), 400); };
const explorer = (act: () => void) => () => { showEnd("left", "explorer"); setTimeout(act, 400); };
/** `is`: drawn there, or drawn as a page here though it belongs in Settings or on another page. */
export const HOMES: Record<number, { where: string; go: () => void }> = {
  1: { where: "A page of the way in", go: () => wayTo("reopen") },
  5: { where: "A page in a tab", go: page(5) },
  6: { where: "A row in Notices", go: () => showEnd("right", "notices") },
  7: { where: "A page in a tab", go: page(7) },
  8: { where: "A page in a tab", go: page(8) },
  10: { where: "The one line of Doctor's page", go: said("Could not read what would move. Nothing was moved", page(8)) },
  15: { where: "A page of the way in", go: () => leaveFor("create") },
  21: { where: "A page in a tab", go: page(21) },
  23: { where: "An ask", go: asks("permission", { command: "claude --model lantern-large", short: "Approve claude-large", q: "Approve claude-large?", facts: [{ says: "A chat waits to start. This is the whole command." }], notes: ["From purlis.toml, in this project", "Never approved on this Mac before"], inTerminal: false, more: undefined, yes: { says: "Approve", working: "Approving", done: "claude-large is approved", variant: "grants", ms: 90 }, no: { says: "Not now", done: "Not approved" } }) },
  26: { where: "An ask", go: asks("question", { q: "Should the old column stay until the next release?", short: "Should the old column stay?" }) },
  27: { where: "The main area", go: page(27) },
  28: { where: "Typed in its row. F2 there", go: chatRow },
  29: { where: "Typed in its tab. F2 in the chat's tab", go: () => { const s = get(), id = s.order.find((one) => s.chats[one].project === s.project && s.chats[one].from === undefined); if (id) openChat(id); setTimeout(() => id && renameChat(id, true), 500); } },
  30: { where: "⌘K's second step", go: () => second(30) },
  31: { where: "⌘K's second step", go: () => second(31) },
  32: { where: "⌘K's second step", go: () => second(32) },
  45: { where: "Settings › Allowed", go: settled("you.allowed") },
  48: { where: "Typed in a new row of Explorer", go: explorer(newFile) },
  49: { where: "Typed in its row. F2 there", go: explorer(() => renameFile("src/basket/price.ts", "price.ts", ["keep.ts", "keep.test.ts", "BasketLine.tsx"])) },
  52: { where: "The one line, where the files were dropped", go: said("2 of 5 files were not imported", () => showEnd("left", "explorer"), "explorer") },
  57: { where: "The pane's one line", go: said("Purlis could not open that link: storefront/releases") },
  60: { where: "⌘K's second step", go: () => second(60) },
  62: { where: "The pane's one line", go: said("Purlis did not open that link") },
  68: { where: "At once, with Undo", go: undone("design-kit is removed from checkout-flow. Nothing is deleted", undefined, "repos", "design-kit") },
  72: { where: "At once, with Undo", go: undone("The branch date-picker-trial is deleted. No commit is lost", () => openPage("diff", "basket-survives-a-reload"), "repos", "date-picker-trial") },
  77: { where: "The main area", go: page(77) },
  65: { where: "Settings › Workspace › About", go: settled("workspace.about") },
  82: { where: "Settings › Accounts", go: settled("you.accounts") },
  90: { where: "⌘K's second step", go: () => second(90) },
  94: { where: "Typed in its row", go: () => { set((was) => ({ it: { ...was.it, vault: "open" } })); openPage("vault", STAGING); setTimeout(() => renameSecret("CARD_TEST_KEY", "CARD_TEST_KEY", []), 500); } },
  98: { where: "Settings › Pools", go: () => { settled("you.machine.pools")(); putSettings({ adding: true }); } },
  100: { where: "The new pool's own tab, Profiles", go: () => { settled("you.machine.pools")(); putSettings((was) => ({ adding: false, removed: was.removed.filter((one) => one !== "harbour"), pool: "harbour", tab: "profiles", inPool: true })); } },
  117: { where: "The persona's page", go: () => openPage("persona", "reviewer") },
  119: { where: "Settings › Extensions", go: settled("project.extensions") },
  128: { where: "At once, with Undo", go: undone("Write release notes is archived", skills, "skills", "Write release notes") },
  129: { where: "At once, with Undo", go: undone("Write release notes is deprecated", skills, "skills", "deprecated:Write release notes") },
  130: { where: "The skill's page", go: skills },
  134: { where: "Skills, How chats get them", go: () => openPage("skills", "all") },
  135: { where: "Skills, How chats get them", go: () => openPage("skills", "all") },
  138: { where: "The one line, where it was pressed", go: said("This page cannot be pinned") },
  139: { where: "At once, in one line. Its pin is not drawn, so no Undo", go: said("Basket report is unpinned from checkout-flow. Pin it again on its own page", undefined, "foot") },
  142: { where: "Beside the page it shows", go: page(142) },
  144: { where: "A line with the second answer", go: said("harbour is kept for you") },
};
/** The window has to be free of Settings and of a dialog first. */
export const goHome = (row: number) => { putSettings({ open: false }); set({ dialog: null }); setTimeout(HOMES[row].go, 200); };

/** A row of the list from its real place: what it is on is known there. Settings stays open for what belongs in it. */
way.go = (row, on = {}) => {
  const { name, chat, id } = on, s = get(), front = frontOf(s), it = chat ?? (front && !front.startsWith("page:") ? front : undefined);
  if (row === 28 && chat) { showEnd("left", "chats"); return void setTimeout(() => renameChat(chat), 350); }
  if (row === 29 && id) { openChat(id); return void setTimeout(() => renameChat(id, true), 350); }
  if (row === 49 && id) return void setTimeout(() => renameFile(id, id.split("/").at(-1)!, ["keep.ts", "keep.test.ts", "price.ts", "BasketLine.tsx"]), 200);
  if (row === 94 && name) return naming.secret(id ?? name, name, []);
  if (row === 68 && name) return undone(`${name} is removed from ${wsOf(s)}. Nothing is deleted`, undefined, "repos", name)();
  if (row === 72 && name) { const why = keepsBranch(name); return why ? say(why, undefined, "repos") : undone(`The branch ${name} is deleted. No commit is lost`, undefined, "repos", name)(); }
  if (row === 128 && name) return undone(`${name} is archived`, undefined, "skills", name)();
  if (row === 129 && name) return undone(`${name} is deprecated`, undefined, "skills", `deprecated:${name}`)();
  // Both can be put back, so neither asks first. A file a chat works on still does.
  if (row === 51 && (id ?? name) && !(/keep\.ts$/.test(id ?? name!) && !s.first)) return undone(`${name ?? id} is in the Trash`, undefined, "explorer", id ?? name)();
  if (row === 127 && name) return undone(`${name} is deleted`, undefined, "skills", name)();
  if (row === 26 && chat) openChat(chat);
  // What was pressed goes along, so that the dialog speaks of it.
  if (row === 32 && name) picked = name;
  if (row === 27 && chat) return openPage("modal", `27~${chat}`);
  if ([25, 50, 51, 64].includes(row) && (name || chat) && !HOMES[row]) return askFor({ is: "modal", row, name, chat: it });
  const home = HOMES[row];
  if (!home) return askFor({ is: "modal", row, name, chat: it });
  if (home.where.startsWith("Settings") || [30, 31, 32, 60, 90].includes(row)) { if (!home.where.startsWith("Settings")) putSettings({ open: false }); return home.go(); }
  putSettings({ open: false });
  return home.go();
};
way.page = (kind, key) => { putSettings({ open: false }); openPage(kind, key); };
