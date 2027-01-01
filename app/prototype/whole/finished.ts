// PROTOTYPE (#10909), throwaway: never merged. Finished work, its rules (finished-work-grilled.md): what purlis can say of the proof, which
// piece comes next, and what becomes of a comment. "Done" means "I have read it": it merges, pushes and removes nothing.
import { changedHere, isFolder, mergeApart, textsOf } from "./folder";
import { branchOf, isBack, worksOn, type Chat } from "./data";
import type { State } from "../calm/Shape";
import { waitsNow, whenDone, writesIn, type Waits } from "../one/waiting";
import { foldOver, listen, frontOf, get, heldBack, listedIn, openChat, panesOf, pickChat, replacePane, say, set, tabOf, wrote, wsOf, type S } from "./store";

export type Hunk = { id: string; at: string; from: number; lines: string[] };
/** A file that can't be read as the others are: what it is, in one line. */
export type Hard = { is: "secret" | "huge" | "none" | "outside" | "renamed" | "spaces" | "picture" | "table"; says: string; /** How many lines came and went, where not all of them are drawn. */ lines?: [number, number]; rows?: string[][] };
export type Changed = { file: string; /** Why it stands first. */ note?: string; hunks: Hunk[]; hard?: Hard };
/** What purlis saw of the checks: the only thing it says about proof. */
export type Proof = { is: "failed" | "none ran" | /** You said no to them. */ "denied" | /** Nobody answered. */ "never" | "after" | "skipped" | "passed" | "unknown" | "nothing" | "no file" | /** Main came in after them. */ "main" | /** The turn was stopped before its end. */ "stopped"; n?: number; /** `unknown`: why nobody can tell how the run ended (64.1). */ why?: "inside" | "codex" };
export type Piece = {
  proof: Proof; asked?: string; says: string; files: Changed[]; /** What a rule names: generated and lock files, and the lines that changed in them. */ rest?: string[]; restLines?: [number, number]; output?: string[];
  /** Files not committed, who else made it, and what main says to a merge. */
  loose?: string[]; by?: string[]; clash?: boolean; /** Commits main has and its branch has not. */ newer?: number; /** Another chat that changes the same lines. */ beside?: string; /** No repo: no earlier version. */ bare?: boolean;
};
export type Comment = { id: string; file: string; hunk: string; from: number; to: number; line: string; says: string; is?: "sent" | "changed" | "same" | "gone"; /** With which message it went, counted. */ went?: number; /** Its field was left before it was kept: it stays in sight and goes with no message. */ half?: true };
/** A field that is open: its words are kept with the others from the first letter on. */
export type Writing = Omit<Comment, "id" | "is"> & { id?: string };
export type Fin = {
  writing?: Writing; /** Words sent since the person last said "Read", and whether a turn has ended after them. */ asks?: { says: string; done: boolean; went: number; /** Its turn was stopped before its end. */ stopped?: boolean }[];
  on?: "changes" | "terminal"; read?: string; comments: Comment[]; sent: Comment[]; since?: Changed[]; /** What changed while the person reads and the chat works: one line says so. */ newer?: Changed[]; says?: string; /** What was sent last, in short. */ asked?: string; all?: boolean;
  /** Written while it works: they go when its turn ends. */ held?: boolean; /** Why they still wait, where it is not the turn. */ waits?: Waits; words?: string; clash?: boolean; merged?: boolean; shown?: boolean;
  /** What the last run says, once one came after the first. */ proof?: Proof; output?: string[]; /** Never in sight when the words were sent: they stay in the list. */ left?: string[];
  /** When it was merged, and what changed after that. */ mergedAt?: string; later?: string[]; /** Files the person said are fine, unread. */ fine?: string[]; /** It took main in. */ upToDate?: boolean; /** When, among all merges of the project: what was merged later is newer than it. */ tick?: number; /** For scripts: no test lost lines. */ whole?: boolean; discarded?: boolean; /** It went out with the main it was merged into. */ pushed?: boolean; /** Its own branch went out, and its request is open. */ out?: boolean; seen?: string; gone?: "pushed" | "only";
};
const NONE: Fin = { comments: [], sent: [] };
export const finOf = (s: S, id: string): Fin => s.fin[id] ?? NONE;
export const putFin = (id: string, to: Partial<Fin>) => set((s) => ({ fin: { ...s.fin, [id]: { ...finOf(s, id), ...to } } }));
/** Every merge, and every time a branch takes main in, has the next number. */
let ticks = 0;
export const clock = () => new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

// ---- The five that stand ready -------------------------------------------------------------------------------------
const hunk = (id: string, at: string, from: number, ...lines: string[]): Hunk => ({ id, at, from, lines });
const RENAMED = ["src/buyer/api.ts", "src/buyer/Buyer.tsx", "src/buyer/list.ts", "src/checkout/address.ts", "src/invoice/head.ts", "src/mail/receipt.ts", "docs/buyers.md"];
const HARD = "0:9106";
const FIVE: Record<string, Piece & { name: string; who: string }> = {
  "0:9101": { name: "Add a dark mode switch", who: "steward", proof: { is: "passed" }, says: "The switch follows the system. 12 tests passed. The change is on this chat's branch.",
    output: ["> npm test", "12 passed, 0 failed", "Done in 4.1 s"],
    files: [{ file: "src/theme.ts", hunks: [hunk("d1", "themes", 12, "  export const light = make(\"light\");", "+ export const dark = make(\"dark\");", "+ export const asked = matchMedia(\"(prefers-color-scheme: dark)\");", "+ export const now = () => (asked.matches ? dark : light);", "  ", "  export function apply(theme: Theme) {")] }] },
  "0:9102": { name: "Round tax per line, not per invoice", who: "builder", proof: { is: "after", n: 3 }, loose: ["src/invoice/tax.ts", "src/invoice/TaxLine.tsx"], beside: "Fix the rounding on split invoices",
    says: "Tax is rounded on each line now, and the sum is the sum of the lines. I changed the wording in three files after the tests, which does not touch the numbers. The old rounding stays for invoices written before today, because their totals were already sent. One test compared the total to the cent and had to be written again.",
    output: ["> npm test", "38 passed, 0 failed", "Done in 11.8 s", "3 files were edited after this: tax.ts, TaxLine.tsx, tax.md"],
    files: [
      { file: "src/invoice/tax.ts", note: "Edited after the tests", hunks: [hunk("r1", "taxOf", 21, "  export function taxOf(lines: Line[], rate: number) {", "- const sum = lines.reduce((all, one) => all + one.price * one.count, 0);", "- return round(sum * rate);", "+ return lines.reduce((all, one) => all + round(one.price * one.count * rate), 0);", "  }"), hunk("r2", "before", 40, "+ /** Invoices written before the change keep the total that was sent. */", "+ export const before = (invoice: Invoice) => invoice.written < CHANGED;")] },
      { file: "src/invoice/TaxLine.tsx", note: "Edited after the tests", hunks: [hunk("r3", "TaxLine", 9, "- <td>Tax</td>", "+ <td>Tax on this line</td>")] },
      { file: "docs/tax.md", note: "Edited after the tests", hunks: [hunk("r4", "Rounding", 3, "- Tax is rounded once, on the total.", "+ Tax is rounded on each line. The total is the sum of the lines.")] },
      { file: "src/invoice/tax.test.ts", note: "A test lost 4 lines", hunks: [hunk("r5", "rounds", 14, "- it(\"rounds the total\", () => {", "-   expect(taxOf(three, 0.19)).toBe(5.70);", "-   expect(taxOf([], 0.19)).toBe(0);", "- });", "+ it(\"rounds each line\", () => expect(taxOf(three, 0.19)).toBe(5.71));")] },
      { file: "src/invoice/pdf.ts", hunks: [hunk("r6", "foot", 88, "- foot.write(`Tax ${taxOf(all, rate)}`);", "+ foot.write(`Tax ${before(invoice) ? invoice.tax : taxOf(all, rate)}`);")] },
      { file: "src/invoice/export.ts", hunks: [hunk("r7", "row", 31, "- tax: taxOf(all, rate),", "+ tax: before(invoice) ? invoice.tax : taxOf(all, rate),")] },
      { file: "src/money/round.ts", hunks: [hunk("r8", "round", 2, "- export const round = (n: number) => Math.round(n * 100) / 100;", "+ export const round = (n: number) => Math.round((n + Number.EPSILON) * 100) / 100;")] },
    ] },
  "0:9103": { name: "Ask again when the network drops", who: "analyst", proof: { is: "failed" }, says: "It asks three times and waits longer each time. One test still fails: I think the test waits too short, and I left it for you.",
    output: ["> npm test", "✗ asks again after the network drops", "    expected 3 calls, got 2", "    src/net/again.test.ts:22", "26 passed, 1 failed", "Done in 9.3 s"],
    files: [
      { file: "src/net/again.ts", hunks: [hunk("n1", "again", 5, "+ export async function again<T>(ask: () => Promise<T>, times = 3): Promise<T> {", "+   for (let at = 1; ; at += 1) {", "+     try { return await ask(); } catch (error) { if (at === times) throw error; }", "+     await wait(200 * 2 ** at);", "+   }", "+ }")] },
      { file: "src/net/again.test.ts", hunks: [hunk("n2", "asks again after the network drops", 16, "+ it(\"asks again after the network drops\", async () => {", "+   const ask = drops(2);", "+   await again(ask);", "+   expect(ask).toHaveBeenCalledTimes(3);", "+ });")] },
      { file: "src/net/get.ts", hunks: [hunk("n3", "get", 11, "- const got = await fetch(url);", "+ const got = await again(() => fetch(url));")] },
    ] },
  "0:9104": { name: "Rename customer to buyer everywhere", who: "builder", proof: { is: "skipped", n: 1 }, by: ["Rename it in the mails", "Rename it in the docs"], newer: 4,
    says: "Every customer is a buyer now, in the code, the mails and the docs. The generated files were made anew.",
    output: ["> npm test", "212 passed, 0 failed, 1 skipped", "    skipped: old links still open", "Done in 48.0 s"],
    files: [
      { file: "src/buyer/links.test.ts", note: "A test is skipped now", hunks: [hunk("b0", "old links", 8, "- it(\"old links still open\", () => {", "+ it.skip(\"old links still open\", () => {")] },
      ...RENAMED.map((file, at): Changed => ({ file, hunks: [hunk(`b${at + 1}`, file.endsWith(".md") ? "Who buys" : "buyer", 6 + at * 7, file.endsWith(".md") ? "- A customer has one address." : "- const who = await customerOf(order);", file.endsWith(".md") ? "+ A buyer has one address." : "+ const who = await buyerOf(order);")] })),
      ...["src/buyer/index.ts", "src/routes.ts"].map((file, at): Changed => ({ file, hunks: [hunk(`c${at}`, "names", 3 + at * 20, "- export { customerOf } from \"./customer\";", "+ export { buyerOf } from \"./api\";")] })),
    ], restLines: [286, 241], rest: ["package-lock.json", ...Array.from({ length: 30 }, (_, at) => `src/generated/${["buyer", "order", "invoice", "address", "receipt", "basket"][at % 6]}${at < 6 ? "" : at < 12 ? ".query" : at < 18 ? ".input" : at < 24 ? ".type" : ".mock"}.ts`)] },
  "0:9105": { name: "Write down how a refund works", who: "steward", proof: { is: "nothing" }, bare: true, says: "refund.md says who may refund, how long it takes and what the buyer sees. I asked nothing, because the notes had it all.",
    files: [{ file: "refund.md", note: "New", hunks: [hunk("w1", "", 1, "+ # How a refund works", "+ ", "+ A refund goes back the way the money came. It takes 3 to 5 days.", "+ Whoever wrote the invoice may refund it, up to 14 days after it was paid.", "+ The buyer sees \"On its way back\" from the moment the refund is sent.")] }] },
  // Under Try: every kind of file that is hard to read, each once. The secret stands first, and its value is in no line of the page.
  [HARD]: { name: "Take cards in the new shop", who: "builder", proof: { is: "passed" }, says: "Cards work in the new shop. I moved the code that charges them, and made the tax rates and the icon anew.",
    output: ["> npm test", "41 passed, 0 failed", "Done in 12.6 s"],
    files: [
      { file: "src/pay/settings.ts", hard: { is: "secret", says: "Line 4 looks like a secret key. Its value is hidden here." }, hunks: [hunk("h1", "settings", 3, "  export const settings = {", "+ key: \"••••••••••••\",", "+ currency: \"EUR\",", "  };")] },
      { file: "src/pay/charge.ts", hard: { is: "renamed", says: "Was src/pay/take.ts. One line changed in it." }, hunks: [hunk("h2", "charge", 7, "- export async function take(order: Order) {", "+ export async function charge(order: Order) {")] },
      { file: "../rates/eu.ts", hard: { is: "outside", says: "Outside this task's folder. It changed already, and no merge or discard takes it along." }, hunks: [hunk("h3", "eu", 12, "- export const reduced = 0.07;", "+ export const reduced = 0.09;")] },
      { file: "data/prices.csv", hard: { is: "table", says: "A table. 2 cells changed, 1 row is new.", lines: [3, 2], rows: [["Article", "Price", "Tax"], ["Bread", "3.20", "0.07>0.09"], ["Milk", "1.10>1.15", "0.07"], ["+Honey", "6.40", "0.07"]] }, hunks: [] },
      { file: "assets/basket.svg", hard: { is: "picture", says: "A picture, before and after.", lines: [3, 2] }, hunks: [] },
      { file: "data/rates.json", hard: { is: "huge", says: "48,210 lines, 3.1 MB: too large to show whole. Opened, you see its first lines.", lines: [48_210, 47_902] }, hunks: [hunk("h4", "the first 4 of 48,210 lines", 1, "  {", "-   \"made\": \"2026-11-30\",", "+   \"made\": \"2026-12-31\",", "    \"rates\": [")] },
      { file: "src/pay/lines.ts", hard: { is: "spaces", says: "Only spaces changed, in 212 lines.", lines: [212, 212] }, hunks: [hunk("h5", "lines", 1, "- export function lines(order: Order) {", "-     return order.lines;", "+ export function lines(order: Order) {", "+   return order.lines;")] },
      { file: "assets/plex.woff2", hard: { is: "none", says: "purlis can't show a font. It was 79 KB and is 84 KB." }, hunks: [] },
    ] },
};
/** Closed at first: what is too much to read, and what has nothing in it. */
export const shutFirst = (id: string) => (FIVE[id]?.files ?? []).filter((one) => one.hard?.is === "huge" || one.hard?.is === "spaces").map((one) => one.file);
/** The lines of files that are not drawn whole, as numbers. */
export const undrawn = (files: Changed[], at: 0 | 1) => files.reduce((all, one) => all + (one.hard?.lines ? one.hard.lines[at] - one.hunks.flatMap((each) => each.lines).filter((line) => line.startsWith(at ? "-" : "+")).length : 0), 0);
/** How many files a piece has, generated ones with it: every place that says a number asks here. */
export const manyIn = (piece: Pick<Piece, "files" | "rest">) => piece.files.length + (piece.rest?.length ?? 0);
export const pieceOn = (branch: string): Piece | undefined => (get()?.edits.length ? undefined : Object.entries(FIVE).find(([id, one]) => !one.bare && branchOf(get()?.chats?.[id])?.name === branch)?.[1]);
/** What stands on the branch of one of them: Repos, the merge and the page count the same files. */
export const filesOn = (branch: string): Changed[] | undefined => {
  const s = get(), apart = s?.edits.length ? Object.values(s.chats).find((one) => !one.here && s.edits.some((each) => each.chat === one.id) && branchOf(one)?.name === branch) : undefined;
  return apart ? changedHere(s, apart) : fiveOn(branch);
};
const fiveOn = (branch: string) => Object.entries(FIVE).find(([id, one]) => !one.bare && branchOf(get()?.chats?.[id])?.name === branch)?.[1].files;
/** What cannot be merged as it stands is refused, and nothing was merged. The page and the question ask the same first. */
export const mergeOf = (id: string): boolean => {
  const s = get(), t = truthOf(s, id);
  if (cannotMerge(t)) { putFin(id, { clash: true }); return false; }
  if (isFolder(s)) mergeApart(id);
  putFin(id, { merged: true, mergedAt: clock(), later: [], clash: false, tick: ++ticks });
  return true;
};
/** Merges that main has and nobody else, of this project. */
export const aheadOf = (s: S) => Object.entries(s.fin).filter(([id, one]) => one.merged && !one.pushed && s.chats[id]?.project === s.project).length;
export const mainWent = () => set((s) => ({ fin: Object.fromEntries(Object.entries(s.fin).map(([id, one]) => [id, one.merged ? { ...one, pushed: true } : one])) }));
/** Its folder is gone, and what was in it that was not committed. */
export const discardOf = (id: string) => putFin(id, { discarded: true, clash: false, since: undefined, newer: undefined, ...(PLANT === "forgets" ? { comments: [], words: "" } : {}) });
/** What the person wrote about a piece and has not sent: it stays with its chat, whatever goes. */
export const keptSays = (s: S, id: string): string => { const fin = finOf(s, id), n = fin.comments.length + (fin.writing?.says.trim() && !fin.writing.id ? 1 : 0), words = Boolean(fin.words?.trim()); return PLANT === "forgets" || (!n && !words) ? "" : `Your ${[n && some(n, "comment"), words && `${n ? "your " : ""}words`].filter(Boolean).join(" and ")} ${n === 1 && !words ? "stays" : "stay"} with the chat.`; };
export const isFive = (id: string) => id in FIVE;
const REFUND = textsOf([{ name: "refund.md" }]);
export function hardToRead() { fiveFinished(true); openFinished(HARD); pickChat(HARD); }
export function fiveFinished(hard = false) {
  set((s) => {
    const at = s.order.findIndex((id) => /search index/.test(s.chats[id]?.name ?? "")), ids = Object.keys(FIVE).filter((id) => !s.chats[id] && (id === HARD) === hard);
    if (at < 0 || ids.length === 0) return {};
    const chats = Object.fromEntries(ids.map((id, n): [string, Chat] => [id, { id, project: 0, name: FIVE[id].name, who: FIVE[id].who, ws: "checkout-flow", state: "ended", news: true, doing: `Finished ${6 + n * 4} min ago`, context: 31 + n * 6, ...(FIVE[id].bare ? { here: true } : { edited: FIVE[id].files[0].file, committed: !FIVE[id].loose }) }]));
    if (hard) return { chats: { ...s.chats, ...chats }, order: [...s.order.slice(0, at), ...ids, ...s.order.slice(at)] };
    return { texts: REFUND, versions: [{ id: "five", at: Date.now() - 24 * 60_000, says: "Before \"Write down how a refund works\"", chat: "0:9105", files: ["refund.md"], texts: {}, left: 3 }], chats: { ...s.chats, ...chats }, order: [...s.order.slice(0, at), ...ids, ...s.order.slice(at)] };
  });
}

/** Every file of a chat's work, on its branch or in the folder itself. */
export const changesOf = (s: S, chat: Chat, onBranch: (name: string) => Changed[]): Changed[] => { const branch = branchOf(chat)?.name; return branch ? onBranch(branch) : chat.here ? changedHere(s, chat) : []; };
/** Any other finished chat: what its branch changed, and no more than purlis saw. */
export function pieceOf(chat: Chat, changed: Changed[]): Piece {
  if (FIVE[chat.id]) return FIVE[chat.id];
  // A new chat's own state says it, never a sentence that stands ready (the first hour, third time, M3).
  const tests = isFolder(get()) ? "nothing" as const : chat.ran ?? "none ran" as const;
  return { proof: { is: changed.length ? tests : "no file" }, files: changed, bare: isFolder(get()) ? chat.here : undefined, says: chat.spoke ?? "", ...(chat.ran === "passed" && changed.length ? { output: ["> npm test", "12 passed, 0 failed", "Done in 4.1 s"] } : {}) };
}
const CODE = /\.(ts|tsx|js|rs|py|go|css)$/;
const some = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;
/** One honest sentence, and the same shorter for its row. No triangle where nothing that runs was changed (take.md, change 1). */
/** Why purlis does not know how the tests ended: "passed" and the tick stand only for a plain run of the command that ended with 0 (64.1). */
const WHY = { inside: "It ran inside another command, so purlis can't tell if it passed.", codex: "Codex doesn't say how it ended, so purlis can't tell if it passed." };
/** Codex gives no exit code: whatever its run was, all that is known is that it ran. */
const knownOf = (proof: Proof, chat: Chat): Proof => (PLANT === "passes" ? (proof.is === "unknown" ? { is: "passed" } : proof) : /codex/i.test(chat.harness ?? "") && ["passed", "skipped", "failed"].includes(proof.is) ? { is: "unknown", why: "codex" } : proof);
export function sentenceOf(piece: Piece): { says: string; short: string; warn: boolean; /** One line more, under it. */ more?: string } {
  const n = piece.proof.n ?? 0, code = piece.files.some((one) => CODE.test(one.file));
  // Only texts changed: no test could have run, so none is spoken of (build 163, point 6).
  if (!code && piece.files.length > 0 && ["nothing", "none ran", "denied", "never"].includes(piece.proof.is)) return { says: `${some(manyIn(piece), "file")} changed while this chat worked`, short: "", warn: false };
  switch (piece.proof.is) {
    case "failed": return { says: "npm test failed", short: "Tests failed", warn: true };
    case "none ran": return { says: "No tests ran", short: "No tests ran", warn: true };
    case "denied": return { says: "Not tested. You did not allow npm test", short: "Not tested", warn: true };
    case "never": return { says: "Not tested. Nobody answered whether npm test may run", short: "Not tested", warn: true };
    case "after": return { says: `${some(n, "edit")} came after npm test passed`, short: `${some(n, "edit")} after the tests`, warn: true };
    case "main": return { says: `main came in after npm test passed${n ? `, ${some(n, "test")} skipped` : ""}`, short: `main came in after the tests${n ? `, ${some(n, "test")} skipped` : ""}`, warn: true };
    case "stopped": return { says: "Stopped in the middle. Not tested since.", short: "Stopped in the middle, not tested since", warn: true };
    case "skipped": return { says: `npm test passed, ${some(n, "test")} skipped`, short: `${some(n, "test")} skipped`, warn: true };
    case "passed": return { says: "npm test passed after the last edit", short: "Tests passed", warn: false };
    case "unknown": return { says: "npm test ran after the last edit", short: "Tests ran", warn: false, more: WHY[piece.proof.why ?? "inside"] };
    case "no file": return { says: "No file changed", short: "No file changed", warn: false };
    default: return { says: "No tests ran", short: "No tests ran", warn: false };
  }
}
// ---- One state of a piece ----------------------------------------------------------------------------------------------
// Every fact stands beside the others and none hides another. Head, row, tab, foot, Merge, Discard, Close and Repos only read it (take.md,
// "Finished work can be trusted"). `?plant=` puts one fault back, for one/truth.mjs.
const PLANT = new URLSearchParams(location.search).get("plant");
const SEEN = new Map<string, Set<string>>();
/** The files of a piece whose last line was in sight. */
export const seenOf = (id: string) => { const had = SEEN.get(id) ?? new Set<string>(); SEEN.set(id, had); return had; };
export type Truth = {
  id: string; name: string; branch?: string; repo: string; piece: Piece; plant: string | null;
  /** What the last run of the tests says of the files as they are. */ proof: { says: string; short: string; warn: boolean; more?: string };
  /** Files outside its folder: no merge takes them, though the tests ran with them. */ behindFiles: string[]; /** Lines that look like a secret and were said to be fine. */ saidFine: string[];
  works: boolean; unseen: string[]; /** Generated and lock files nobody opened: a name in sight is no file in sight. */ unopened: string[]; many: number; loose: string[]; unsaved: boolean; comments: number; words: boolean; /** Files whose tests lost lines: as loud as a skipped test. */ cut: string[]; /** Files with a line that looks like a secret, until the person says it is fine. */ secret: string[];
  merged: "no" | "some" | "all"; later: string[]; behind: number; read?: string; gone?: "pushed" | "only"; /** What was on a runner that is gone. */ lost: string[];
  /** The person went back to a version from before it. */ undone: boolean; discarded: boolean;
  /** Something of the work is not as one would wish: the triangle, and no blue button that leaves. */ doubt: boolean;
};
export function truthOf(s: S, id: string, changed?: Changed[]): Truth {
  const chat = s.chats[id], fin = finOf(s, id), five = FIVE[id];
  const had = pieceOf(chat, changed ?? (isFolder(s) ? changedHere(s, chat) : chat.edited ? [{ file: chat.edited, hunks: [] }] : []));
  const mine = s.edits.filter((one) => one.chat === id), wentBack = chat.here === true && mine.length > 0 && mine.every((one) => s.out.includes(one.at));
  const undone = wentBack || (five?.bare === true && had.files.every((one) => !(one.file in s.texts))), discarded = fin.discarded === true, none = undone || discarded || fin.gone === "only";
  const piece: Piece = { ...had, proof: knownOf(fin.proof ?? had.proof, chat), output: none ? undefined : fin.output ?? had.output, ...(none ? { files: [], rest: undefined } : {}) };
  const proof = undone ? { says: wentBack && s.backAt ? `You went back at ${s.backAt}` : "You went back to before it", short: "", warn: false } : discarded ? { says: "You discarded its folder", short: "", warn: false } : none && had.proof.is !== "no file" ? { ...sentenceOf({ ...piece, files: had.files }) } : sentenceOf(piece);
  const loose = chat.committed || none || fin.gone || had.bare ? [] : five ? had.loose ?? [] : chat.edited && !isFolder(s) && !chat.here ? (changed?.map((one) => one.file) ?? [chat.edited]) : [];
  const later = fin.merged && PLANT !== "merged" ? fin.later ?? [] : [], merged = !fin.merged ? "no" : later.length ? "some" : "all";
  const unsaved = loose.length > 0 || (chat.loose === true && !none);
  const seen = seenOf(id), fine = fin.fine ?? [], secret = merged === "all" ? [] : piece.files.filter((one) => one.hard?.is === "secret" && !fine.includes(one.file)).map((one) => one.file), cut = fin.whole ? [] : piece.files.filter((one) => /^A test lost/.test(one.note ?? "")).map((one) => one.file);
  // After every merge the others are counted again: what went into main since this one last met it.
  const branch = branchOf(chat)?.name, since = isFolder(s) || !branch ? 0 : Object.entries(s.fin).filter(([other, one]) => other !== id && one.merged && (one.tick ?? 0) > (fin.tick ?? 0) && FIVE[other] && five).length;
  return {
    id, name: chat.name, branch: branchOf(chat)?.name, repo: five ? "storefront" : worksOn(chat)?.[0] ?? chat.ws, piece, plant: PLANT, proof, works: ["working", "needs"].includes(chat.state) && !(chat.state === "needs" && s.rest[id]),
    behindFiles: piece.files.filter((one) => one.hard?.is === "outside").map((one) => one.file), saidFine: piece.files.filter((one) => one.hard?.is === "secret" && fine.includes(one.file)).map((one) => one.file),
    unseen: piece.files.filter((one) => one.hard?.is !== "outside").map((one) => one.file).filter((one) => !seen.has(one) && !fine.includes(one)), unopened: (piece.rest ?? []).filter((one) => !seen.has(one)), many: manyIn(piece) - piece.files.filter((one) => one.hard?.is === "outside").length, loose, unsaved, comments: fin.comments.length, words: Boolean(fin.words?.trim() || fin.writing?.says.trim()),
    merged, later, cut, secret, behind: (fin.upToDate ? 0 : had.newer ?? 0) + since, read: fin.read, gone: fin.gone, lost: fin.gone === "only" ? had.files.map((one) => one.file) : [], undone, discarded,
    doubt: !discarded && !undone && (merged === "some" || fin.gone === "only" || (merged === "all" && (piece.proof.is === "failed" || piece.proof.is === "skipped" || cut.length > 0)) || (merged === "no" && (proof.warn || piece.proof.is === "unknown" || unsaved || cut.length > 0 || secret.length > 0))),
  };
}
const names = (all: string[], most = 3) => { const some_ = all.slice(0, most), rest = all.length - some_.length; return rest ? `${some_.join(", ")} and ${rest} more` : some_.length < 2 ? some_.join("") : `${some_.slice(0, -1).join(", ")} and ${some_.at(-1)}`; };
/** Why it cannot be merged now. `sure`: it would be refused; else it only has to wait for something. */
export function cannotMerge(t: Truth): { says: string; sure: boolean; fix?: string } | undefined {
  if (t.works) return { says: "It works. Merge when it has ended.", sure: false };
  if ((t.comments || t.words) && t.plant !== "unsent") return { says: t.comments ? firstSays(finOf(get(), t.id).comments) : "Send or remove your words first.", sure: false };
  if (t.gone) return { says: "Its runner is gone, so purlis has no branch of it here.", sure: true };
  const why = [...(t.loose.length ? [{ says: `${some(t.loose.length, "file")} ${t.loose.length === 1 ? "is" : "are"} not committed`, fix: `Commit the ${some(t.loose.length, "file")} not committed yet.` }] : []), ...(t.behind ? [{ says: `main has ${some(t.behind, "newer commit")}`, fix: `Merge main into ${t.branch} and keep both sides where they meet.` }] : [])];
  // Every reason at once, so that nobody goes round twice (attack 50).
  return why.length === 0 ? undefined : { says: why.map((one) => one.says).join(", and "), sure: true, fix: `${why.map((one) => one.fix).join(" ")} Then run npm test again.` };
}
/** A test that lost lines, by the name of its file. */
export const secretSays = (file: string) => `A line looks like a secret key: ${file.split("/").at(-1)}`;
export const cutSays = (file: string) => `A test lost 4 lines: ${file.split("/").at(-1)}`;
/** Every doubt a merge would take with it: said in its question, and in short on its button. */
export function doubtsOf(t: Truth): { says: string[]; short: string } {
  if (t.plant === "doubts") return { says: [], short: "" };
  const n = t.piece.proof.n ?? 1, run = { failed: "a failed test", unknown: "tests purlis can't judge", "none ran": "no test run", denied: "no test run", never: "no test run", after: `${some(n, "edit")} after the tests`, skipped: some(n, "skipped test"), main: "no test since main came in", stopped: "no test since it was stopped" } as Record<string, string>;
  const short = [t.secret.length ? "a secret key" : "", t.proof.warn || t.piece.proof.is === "unknown" ? run[t.piece.proof.is] : "", t.cut.length ? "a test that lost lines" : "", notRead(t) ? `${some(notRead(t), "file")} not shown` : ""].filter(Boolean);
  return { says: [...t.secret.map(secretSays), t.proof.warn ? t.proof.says : t.piece.proof.is === "unknown" ? `${t.proof.says}. ${t.proof.more!.slice(0, -1)}` : "", ...t.cut.map(cutSays), unreadSays(t)].filter(Boolean), short: short.length ? ` with ${[short.slice(0, -1).join(", "), short.at(-1)].filter(Boolean).join(" and ")}` : "" };
}
export const isLock = (file: string) => /(^|[/-])lock\.|\.lock$|lock\.(json|yaml)$/.test(file);
const notRead = (t: Truth) => t.unseen.length + t.unopened.length;
/** One word and one count for all that was not read, in the line, in Merge's question and on its button. */
export function unreadSays(t: Truth): string {
  const all = notRead(t), n = t.unopened.length, locks = t.unopened.filter(isLock).length;
  const kind = locks === 0 ? "generated" : locks === n ? (n === 1 ? "a lock file" : "lock files") : "generated or lock files";
  return all ? `${all} of ${some(t.many, "file")} not shown${n ? `, ${n === all ? (n === 1 ? "" : "all ") : `${n} of them `}${kind}` : ""}` : "";
}
/** What exists nowhere else, first and by name, before a question that destroys it or puts it out of sight. */
export const looseSays = (t: Pick<Truth, "loose">, then: string) => (t.loose.length ? `${some(t.loose.length, "file")} not committed ${then.replace(/^(goes|stays)/, (one) => (t.loose.length === 1 ? one : one === "goes" ? "go" : "stay"))}: ${names(t.loose)}.` : "");
/** The mark of a chat: a tick says that the work is well, not that the program ended. */
export const markOf = (s: S, chat: Chat): State => (chat.state === "ended" && !chat.id.startsWith("page:") && truthOf(s, chat.id).doubt ? "doubt" : isBack(chat) ? "needs" : chat.state);
/** The second line of its row. Reading takes only the weight away: a doubt stays until somebody merges, sends back or discards. */
export function rowSays(s: S, chat: Chat): { says: string; warn?: boolean } | undefined {
  if (isBack(chat)) return { says: chat.doing };
  if (chat.state !== "ended") return undefined;
  const t = truthOf(s, chat.id);
  if (t.gone === "only") return { says: "Lost with its runner", warn: true };
  if (t.discarded) return { says: "Discarded" };
  if (t.merged === "all" && t.doubt) return { says: `${[t.proof.warn && t.proof.short, t.cut.length > 0 && "a test lost 4 lines"].filter(Boolean).join(", ").replace(/^./, (one) => one.toUpperCase())}, in main`, warn: true };
  if (t.merged === "some") return { says: `${some(t.later.length, "change")} not in main`, warn: true };
  if (t.merged === "all") return { says: "In main" };
  const says = t.doubt ? [t.secret.length > 0 && "a line looks like a secret key", (t.proof.warn || t.piece.proof.is === "unknown") && t.proof.short, t.cut.length > 0 && "a test lost lines", t.unsaved && "not committed"].filter((one): one is string => Boolean(one)) : chat.news && FIVE[chat.id] && t.merged === "no" && t.proof.short ? [t.proof.short] : [];
  // A warning is never cut in the middle of its point: what has no room is counted, the page says it all (the steward's 244).
  const line = says.join(", "), short = line.length <= 34 ? line : `${says[0]}, ${says.length - 1} more`;
  // That nobody knows how the tests ended is no alarm: with Codex every finished chat would have one.
  return short && says.length ? { says: (says.length === 1 ? line : short).replace(/^./, (one) => one.toUpperCase()), warn: t.doubt && !(says.length === 1 && t.piece.proof.is === "unknown") } : undefined;
}
/** Finished, with something on its branch that is in no main. */
export const notMerged = (s: S) => s.order.filter((id) => { const chat = s.chats[id]; if (!chat || chat.project !== s.project || chat.state !== "ended" || chat.from !== undefined || id.startsWith("page:")) return false; const t = truthOf(s, id); return t.branch !== undefined && t.merged !== "all" && t.piece.files.length > 0; });
/** The commits of a piece that main does not have: one source for the Merge question and for Repos. Its chat may have committed what was loose. */
export const commitsOf = (s: S, id: string) => (truthOf(s, id).merged === "all" ? 0 : 1 + Number(s.chats[id].committed === true && (FIVE[id]?.loose?.length ?? 0) > 0));
/** The branches of the pieces that stand ready, as Repos says them. */
export const pieceBranches = (s: S) => Object.keys(FIVE).filter((id) => s.chats[id] && s.chats[id].project === s.project && branchOf(s.chats[id])).map((id) => { const t = truthOf(s, id); return { name: t.branch!, fact: t.gone === "only" ? "lost" : t.discarded ? "discarded" : t.loose.length ? `${t.loose.length} new` : t.merged === "some" ? `${t.later.length} ahead` : t.merged === "all" ? "in main" : `${commitsOf(s, id)} ahead` }; });
/** Read from its row, without going on. */
export function readHere(id: string) {
  const s = get(), t = truthOf(s, id);
  if (t.comments || t.words) return say(t.comments ? firstSays(finOf(s, id).comments) : "Send or remove your words first.");
  putFin(id, { read: clock() });
  set((now) => ({ chats: { ...now.chats, [id]: { ...now.chats[id], news: false } } }));
  return say(`Read: ${t.name}`, { get chats() { const now = get(); return { ...now.chats, [id]: { ...now.chats[id], news: true } }; }, get fin() { const now = get(); return { ...now.fin, [id]: { ...finOf(now, id), read: undefined } }; } });
}

// ---- Where it is shown -----------------------------------------------------------------------------------------------
export const isFinished = (chat: Chat | undefined) => chat !== undefined && !chat.id.startsWith("page:") && chat.state === "ended" && chat.news;
/** Whether a pane has Changes and Terminal: a chat that finished, and one that was shown so and works again. */
export const hasBoth = (s: S, id: string) => isFinished(s.chats[id]) || s.fin[id]?.on !== undefined;
export const showsChanges = (s: S, id: string) => hasBoth(s, id) && s.fin[id]?.on === "changes";
/** Opened from the list or by "Done, next". One that finishes in front of the person stays on its terminal. */
export function openFinished(id: string) {
  const s = get(), was = frontOf(s);
  if (!isFinished(s.chats[id])) return;
  if (was !== undefined && was !== id && !isFinished(s.chats[was]) && !s.fin[was]?.read) set({ walk: was });
  putFin(id, { on: "changes", seen: clock() });
  foldOver();
}

// ---- Done, next --------------------------------------------------------------------------------------------------------
const unread = (s: S) => s.order.filter((id) => isFinished(s.chats[id]) && s.chats[id].project === s.project && s.chats[id].from === undefined);
/** The next one to read below this one in Chats, then from the top: this workspace only, never an ask, never one a chat asked for. */
export function nextAfter(s: S, id: string) {
  const here = s.order.filter((one) => one === id || (unread(s).includes(one) && listedIn(s, wsOf(s), one))), at = here.indexOf(id);
  return [...here.slice(at + 1), ...here.slice(0, Math.max(0, at))][0];
}
export const elsewhere = (s: S) => unread(s).filter((id) => !listedIn(s, wsOf(s), id)).length;
export function goNext(id: string) {
  const to = nextAfter(get(), id);
  if (to === undefined) return false;
  openFinished(to);
  const tab = tabOf(get());
  if (tab && panesOf(tab.tree).includes(id) && !get().tabs.some((one) => panesOf(one.tree).includes(to))) replacePane(id, to); else pickChat(to);
  setTimeout(() => { (document.querySelector<HTMLElement>(`[data-pane="${to}"] .fw-write textarea`) ?? document.querySelector<HTMLElement>(`[data-pane="${to}"] .fw`))?.focus({ preventScroll: true }); document.querySelector(`[data-view="chats"] [data-row="${to}"]`)?.scrollIntoView({ block: "nearest" }); }, 60);
  return true;
}
/** Read. Nothing is merged, pushed or removed. `byKey`: a failed test stops the key, never the button. */
export function doneWith(id: string, byKey = false): string | undefined {
  keepWriting(id);
  const s = get(), chat = s.chats[id], fin = finOf(s, id);
  if (!isFinished(chat)) { goNext(id); return undefined; }
  if (fin.comments.length > 0 || fin.words?.trim()) return fin.comments.length ? firstSays(fin.comments) : "Send or remove your words first.";
  if (byKey && truthOf(s, id).piece.proof.is === "failed") { putFin(id, { on: "changes", shown: true }); return "npm test failed. The button goes on, the key does not."; }
  // Undo puts back this piece and the place, read at the press: what other chats did meanwhile stays.
  const before: Partial<S> = { tabs: s.tabs, front: s.front, get chats() { const now = get(); return { ...now.chats, [id]: { ...now.chats[id], news: true } }; }, get fin() { const now = get(); return { ...now.fin, [id]: { ...finOf(now, id), read: undefined, on: "changes" as const } }; } };
  set((now) => ({ chats: { ...now.chats, [id]: { ...now.chats[id], news: false } }, fin: { ...now.fin, [id]: { ...finOf(now, id), read: clock() } } }));
  goNext(id);
  say(`Read: ${chat.name}`, before);
  return undefined;
}
export const backTo = (s: S) => (s.walk !== null && s.chats[s.walk] ? s.chats[s.walk] : undefined);
export const goBackTo = () => { const to = backTo(get()); set({ walk: null }); if (to) openChat(to.id); };

// ---- Comments ------------------------------------------------------------------------------------------------------------
let made = 0;
export const keepComment = (id: string, one: Omit<Comment, "id"> & { id?: string }) => {
  const all = finOf(get(), id).comments, says = one.says.trim(), rest = all.filter((two) => two.id !== one.id);
  putFin(id, { writing: undefined, comments: says === "" ? rest : one.id ? all.map((two) => (two.id === one.id ? { ...two, says, half: one.half } : two)) : [...all, { ...one, id: `c${++made}`, says }] });
};
/** Every way to send, to read on and to leave begins with this: what stands in the open field is kept, and is no finished remark
 *  before its own key or Keep was pressed (47.10). One that was finished and not changed stays finished. */
/** The person left the page with a field open: it is open again when they come back, with the cursor where it was (61.2). */
export const reopens = new Map<string, { id: string; caret: number }>();
export const leftHalf = (id: string, one: Writing): Writing => { const had = finOf(get(), id).comments.find((two) => two.id === one.id); return { ...one, half: had && had.says === one.says.trim() && !had.half ? undefined : true }; };
export const keepWriting = (id: string) => { const one = finOf(get(), id).writing; if (one) keepComment(id, leftHalf(id, one)); };
/** What can be sent: remarks that were finished. */
export const readyOf = (fin: Fin) => fin.comments.filter((one) => !one.half || PLANT === "turning");
/** The old fault of 47.9, for the check: a remark's own key sends what is ready as well. */
export const keySends = () => PLANT === "halves";
const firstSays = (all: readonly Comment[]) => { const halves = all.filter((one) => one.half).length; return halves === all.length ? `Keep or remove your ${halves === 1 ? "half written comment" : `${halves} half written comments`} first.` : `Send or remove your ${some(all.length, "comment")} first.`; };
/** The files of a piece with what came of the remarks, all of them since the person last said "Read". */
const sinceOf = (files: readonly Changed[], all: readonly Comment[]): Changed[] => files.flatMap((one): Changed[] => {
  const mine = all.filter((two) => two.file === one.file && (two.is === "changed" || two.is === "gone"));
  return mine.length === 0 ? [] : [{ file: one.file, hunks: one.hunks.filter((each) => mine.some((two) => two.hunk === each.id)).map((each) => ({ ...each, id: `${each.id}s`, lines: each.lines.filter((line) => line[0] !== "-").flatMap((line) => { const by = mine.filter((two) => two.line === line); return by.length ? [`- ${line.slice(2)}`, `+ ${line.slice(2)} // ${by.map((two) => two.says.slice(0, 48)).join("; ")}`] : [`  ${line.slice(2)}`]; }) })) }];
});
/** A remark on a line that was changed already belongs to the line as it was. */
const onItsLine = (files: readonly Changed[], one: Comment): Comment => { const line = files.find((two) => two.file === one.file)?.hunks.find((two) => two.id === one.hunk)?.lines.find((two) => two === one.line || one.line.startsWith(`+ ${two.slice(2)} // `)); return line === undefined ? one : { ...one, line }; };
const messageOf = (fin: Fin) => [fin.words?.trim(), ...readyOf(fin).map((one, at) => `${at + 1}. ${one.file}, ${one.line.slice(2).trim()}: ${one.says}`)].filter(Boolean).join("\n");
/** All of it as one message. A chat at work gets it when its turn ends, never as the answer to an ask. */
export function send(id: string, changed?: Changed[]) {
  keepWriting(id);
  const s = get(), fin = finOf(s, id), chat = s.chats[id], t = truthOf(s, id, changed), piece = t.piece;
  if ((!readyOf(fin).length && !fin.words?.trim()) || heldBack(s, chat) || fin.gone) return;
  if (["working", "needs"].includes(chat.state)) return putFin(id, { held: true, waits: undefined });
  const asks = fin.words ?? "", commits = /\bcommit\b/i.test(asks) && t.loose.length > 0, tries = /\btests?\b/i.test(asks) && ["after", "none ran", "denied", "never", "passed", "skipped", "main", "stopped"].includes(piece.proof.is), takes = /merge main/i.test(asks) && t.behind > 0;
  // Sending is not looking: what was never in sight stays counted, and stays in the list.
  if (t.plant === "sent") for (const one of t.unseen) seenOf(id).add(one);
  const left = t.plant === "sent" ? [] : t.unseen;
  const files = piece.files, sent = readyOf(fin).map((one) => onItsLine(files, one)), message = messageOf(fin);
  const wents = Math.max(0, ...fin.sent.map((one) => one.went ?? 0), ...(fin.asks ?? []).map((one) => one.went)) + 1;
  // Since the person last said "Read": an earlier message stays in sight, with what became of it (attack 50).
  const earlier = fin.read || PLANT === "wipes" ? [] : fin.sent, asks_ = fin.read || PLANT === "wipes" ? [] : fin.asks ?? [], said_ = fin.words?.trim();
  if (s.result?.undo) set({ result: null });
  putFin(id, { asked: [fin.words?.trim(), sent.length ? some(sent.length, "comment") : ""].filter(Boolean).join(", and "), comments: fin.comments.filter((one) => one.half), writing: undefined, sent: [...earlier, ...sent.map((one): Comment => ({ ...one, is: "sent", went: wents }))], asks: [...asks_, ...(said_ ? [{ says: said_, done: false, went: wents }] : [])], words: "", held: false, waits: undefined, read: undefined, clash: false, since: undefined, newer: undefined, left, seen: clock(), on: "changes" });
  wrote(id, message, true);
  // The change that is read stands still: what comes meanwhile is one line in the bar.
  // The last of three commented lines stays as it was: purlis says so, and never "solved".
  const kept = sent.length > 1 ? sent.length - 1 : sent.length, mine_ = sent.map((one, at): Comment => ({ ...one, went: wents, is: one.line[0] === "-" ? "gone" : at < kept ? "changed" : "same" }));
  setTimeout(() => { if (sent.length > 0 && get().chats[id]?.state === "working") putFin(id, { newer: sinceOf(files, [...earlier, ...mine_]) }); }, 3000);
  setTimeout(() => {
    const now = finOf(get(), id);
    if (get().chats[id]?.state !== "working") return;
    const back = [...earlier, ...mine_];
    const since = sinceOf(files, back), anew = sinceOf(files, mine_);
    // It ran the tests again only where a line changed or it was asked to. A test that is switched off stays so until its own line changes.
    const skips = piece.proof.is === "skipped" && !since.some((one) => /test/.test(one.file)), ran = anew.length > 0 || tries, ok = skips ? "it passed, with the same test skipped" : "it passed";
    for (const one of anew) seenOf(id).delete(one.file);
    const did = [commits && `committed ${some(t.loose.length, "file")} on this chat's branch`, takes && "merged main into this branch", tries && anew.length === 0 && `ran npm test again: ${ok}`].filter(Boolean) as string[];
    putFin(id, { sent: back, asks: (now.asks ?? []).map((one) => ({ ...one, done: true })), since, newer: undefined, all: false, ...(ran && !skips && piece.proof.is !== "no file" && piece.proof.is !== "nothing" ? { proof: { is: "passed" as const }, output: ["> npm test", "All passed, 0 failed", "Done in 9.6 s"], shown: false } : {}), ...(takes ? { upToDate: true, tick: ++ticks } : {}), ...(takes && !ran && ["passed", "skipped", "unknown"].includes(piece.proof.is) ? { proof: { is: "main" as const, n: piece.proof.is === "skipped" ? piece.proof.n : undefined } } : {}), ...(now.merged ? { later: [...new Set([...(now.later ?? []), ...since.map((one) => one.file)])] } : {}),
      says: did.length ? `I ${did.join(", and ")}. Nothing is pushed.` : sent.length === 0 ? "I did what you wrote. No line you see here had to change." : kept === sent.length ? `I changed the lines you commented on, and ran npm test again: ${ok}.` : `I changed ${kept} of the ${sent.length} lines. The last one I left: changing it would break the export.` });
    set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "ended", news: true, doing: "Finished just now", ...(commits ? { committed: true } : {}) } } }));
  }, 5000);
}
// ---- A turn that ends, or is stopped, while words wait for it (attack 61) --------------------------------------------------
export const waitsOf = (fin: Fin): Waits | undefined => (fin.held ? fin.waits ?? "turn" : undefined);
const pageOf = (id: string) => () => document.querySelector(`[data-pane="${CSS.escape(id)}"] .fw`);
const goesBy = new Map<string, () => void>();
function tellWaits(id: string, what: "ended" | "stopped" | "done") {
  const fin = finOf(get(), id), then = PLANT === "sendsopen" && what === "ended" && fin.held ? "go" : waitsNow(waitsOf(fin), what, writesIn(pageOf(id)()));
  if (then === undefined) return;
  goesBy.get(id)?.(); goesBy.delete(id);
  if (then === "go") setTimeout(() => { if (!finOf(get(), id).held) return; /* Stopped in the moment between two turns: that is a Stop too. */ if (get().chats[id]?.doing === "Stopped by you") return putFin(id, { waits: "stopped" }); /* A field opened in the last moment holds them as well. */ if (PLANT !== "sendsopen" && writesIn(pageOf(id)())) return tellWaits(id, "ended"); send(id); }, 400);
  else { putFin(id, { waits: then }); if (then === "hand") goesBy.set(id, whenDone(pageOf(id), () => tellWaits(id, "done"))); }
}
const AT_WORK = ["working", "needs"];
let before_: S["chats"] = {};
// However a turn ends and whoever stops it, this hears it: no act has to think of the words that wait.
export const hearTurns = () => listen(() => {
  const { chats, fin } = get(), was = before_; before_ = chats;
  // Before a project is open there are none.
  if (!chats || !fin || !was || chats === was) return;
  for (const id of Object.keys(fin)) {
    const old = was[id]?.state, now = chats[id];
    if (!now || old === undefined || !AT_WORK.includes(old) || AT_WORK.includes(now.state)) continue;
    const stopped = now.doing === "Stopped by you";
    if (stopped && PLANT !== "stoptick" && fin[id].on !== undefined) {
      // Its files are read anew, and no test ran on them: the page and the row say so, and the old tick goes.
      const { newer, since } = fin[id];
      set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "ended", news: true } } }));
      putFin(id, { proof: { is: "stopped" }, output: undefined, shown: false, read: undefined, seen: clock(), newer: undefined, since: newer ?? since, asks: fin[id].asks?.map((one) => ({ ...one, stopped: !one.done || one.stopped })) });
    }
    tellWaits(id, stopped ? "stopped" : "ended");
  }
});
/** A comment whose line is still in sight stands at it, on either side of what changed. */
export const at = (all: readonly Comment[], file: string, hunk: Hunk, line: string) => all.filter((one) => one.file === file && one.hunk === hunk.id.replace(/s$/, "") && (one.line === line || (line[0] === "+" && line.startsWith(`+ ${one.line.slice(2)} // `))));
export const branchName = (chat: Chat) => branchOf(chat)?.name;
