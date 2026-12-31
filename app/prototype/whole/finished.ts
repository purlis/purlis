// PROTOTYPE (#10909), throwaway: never merged. Finished work, its rules (finished-work-grilled.md): what purlis can say of the proof, which
// piece comes next, and what becomes of a comment. "Done" means "I have read it": it merges, pushes and removes nothing.
import { changedHere, isFolder, mergeApart, textsOf } from "./folder";
import { branchOf, type Chat } from "./data";
import { frontOf, get, heldBack, listedIn, openChat, panesOf, pickChat, replacePane, say, set, tabOf, wrote, wsOf, type S } from "./store";

export type Hunk = { id: string; at: string; from: number; lines: string[] };
export type Changed = { file: string; /** Why it stands first. */ note?: string; hunks: Hunk[] };
/** What purlis saw of the checks: the only thing it says about proof. */
export type Proof = { is: "failed" | "none ran" | "after" | "skipped" | "passed" | "unknown" | "nothing" | "no file"; n?: number };
export type Piece = {
  proof: Proof; asked?: string; says: string; files: Changed[]; /** What a rule names: generated and lock files. */ rest?: string[]; output?: string[];
  /** Files not committed, who else made it, and what main says to a merge. */
  loose?: number; by?: string[]; clash?: boolean; /** Commits main has and its branch has not. */ newer?: number; /** Another chat that changes the same lines. */ beside?: string; /** No repo: no earlier version. */ bare?: boolean;
};
export type Comment = { id: string; file: string; hunk: string; from: number; to: number; line: string; says: string; is?: "changed" | "same" | "gone" };
export type Fin = {
  on?: "changes" | "terminal"; read?: string; comments: Comment[]; sent: Comment[]; since?: Changed[]; /** What changed while the person reads and the chat works: one line says so. */ newer?: Changed[]; says?: string; /** What was sent last, in short. */ asked?: string; all?: boolean;
  /** Written while it works: they go when its turn ends. */ held?: boolean; words?: string; clash?: boolean; merged?: boolean; shown?: boolean; seen?: string; gone?: "pushed" | "only";
};
const NONE: Fin = { comments: [], sent: [] };
export const finOf = (s: S, id: string): Fin => s.fin[id] ?? NONE;
export const putFin = (id: string, to: Partial<Fin>) => set((s) => ({ fin: { ...s.fin, [id]: { ...finOf(s, id), ...to } } }));
export const clock = () => new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

// ---- The five that stand ready -------------------------------------------------------------------------------------
const hunk = (id: string, at: string, from: number, ...lines: string[]): Hunk => ({ id, at, from, lines });
const RENAMED = ["src/buyer/api.ts", "src/buyer/Buyer.tsx", "src/buyer/list.ts", "src/checkout/address.ts", "src/invoice/head.ts", "src/mail/receipt.ts", "docs/buyers.md"];
const FIVE: Record<string, Piece & { name: string; who: string }> = {
  "0:9101": { name: "Add a dark mode switch", who: "steward", proof: { is: "passed" }, says: "The switch follows the system. 12 tests passed. The change is on this chat's branch.",
    output: ["> npm test", "12 passed, 0 failed", "Done in 4.1 s"],
    files: [{ file: "src/theme.ts", hunks: [hunk("d1", "themes", 12, "  export const light = make(\"light\");", "+ export const dark = make(\"dark\");", "+ export const asked = matchMedia(\"(prefers-color-scheme: dark)\");", "+ export const now = () => (asked.matches ? dark : light);", "  ", "  export function apply(theme: Theme) {")] }] },
  "0:9102": { name: "Round tax per line, not per invoice", who: "builder", proof: { is: "after", n: 3 }, loose: 2, beside: "Fix the rounding on split invoices",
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
  "0:9104": { name: "Rename customer to buyer everywhere", who: "builder", proof: { is: "skipped", n: 1 }, by: ["Rename it in the mails", "Rename it in the docs"], clash: true, newer: 4,
    says: "Every customer is a buyer now, in the code, the mails and the docs. The generated files were made anew.",
    output: ["> npm test", "212 passed, 0 failed, 1 skipped", "    skipped: old links still open", "Done in 48.0 s"],
    files: [
      { file: "src/buyer/links.test.ts", note: "A test is skipped now", hunks: [hunk("b0", "old links", 8, "- it(\"old links still open\", () => {", "+ it.skip(\"old links still open\", () => {")] },
      ...RENAMED.map((file, at): Changed => ({ file, hunks: [hunk(`b${at + 1}`, file.endsWith(".md") ? "Who buys" : "buyer", 6 + at * 7, file.endsWith(".md") ? "- A customer has one address." : "- const who = await customerOf(order);", file.endsWith(".md") ? "+ A buyer has one address." : "+ const who = await buyerOf(order);")] })),
      ...["src/buyer/index.ts", "src/routes.ts"].map((file, at): Changed => ({ file, hunks: [hunk(`c${at}`, "names", 3 + at * 20, "- export { customerOf } from \"./customer\";", "+ export { buyerOf } from \"./api\";")] })),
    ], rest: ["package-lock.json", ...Array.from({ length: 30 }, (_, at) => `src/generated/${["buyer", "order", "invoice", "address", "receipt", "basket"][at % 6]}${at < 6 ? "" : at < 12 ? ".query" : at < 18 ? ".input" : at < 24 ? ".type" : ".mock"}.ts`)] },
  "0:9105": { name: "Write down how a refund works", who: "steward", proof: { is: "nothing" }, bare: true, says: "refund.md says who may refund, how long it takes and what the buyer sees. I asked nothing, because the notes had it all.",
    files: [{ file: "refund.md", note: "New", hunks: [hunk("w1", "", 1, "+ # How a refund works", "+ ", "+ A refund goes back the way the money came. It takes 3 to 5 days.", "+ Whoever wrote the invoice may refund it, up to 14 days after it was paid.", "+ The buyer sees \"On its way back\" from the moment the refund is sent.")] }] },
};
/** How many files a piece has, generated ones with it: every place that says a number asks here. */
export const manyIn = (piece: Pick<Piece, "files" | "rest">) => piece.files.length + (piece.rest?.length ?? 0);
export const pieceOn = (branch: string): Piece | undefined => (get()?.edits.length ? undefined : Object.entries(FIVE).find(([id, one]) => !one.bare && branchOf(get()?.chats?.[id])?.name === branch)?.[1]);
/** What stands on the branch of one of them: Repos, the merge and the page count the same files. */
export const filesOn = (branch: string): Changed[] | undefined => {
  const s = get(), apart = s?.edits.length ? Object.values(s.chats).find((one) => !one.here && s.edits.some((each) => each.chat === one.id) && branchOf(one)?.name === branch) : undefined;
  return apart ? changedHere(s, apart) : fiveOn(branch);
};
const fiveOn = (branch: string) => Object.entries(FIVE).find(([id, one]) => !one.bare && branchOf(get()?.chats?.[id])?.name === branch)?.[1].files;
/** The forge or git says no: nothing was merged. */
export const mergeOf = (id: string): boolean => { const one = FIVE[id]; if (isFolder(get())) { mergeApart(id); putFin(id, { merged: true }); return true; } if (!one) return true; const no = (one.clash || (one.loose !== undefined && !get().chats[id]?.committed)) && finOf(get(), id).since === undefined; putFin(id, no ? { clash: true } : { merged: true, clash: false }); return !no; };
export const isFive = (id: string) => id in FIVE;
const REFUND = textsOf([{ name: "refund.md" }]);
export function fiveFinished() {
  set((s) => {
    const at = s.order.findIndex((id) => /search index/.test(s.chats[id]?.name ?? "")), ids = Object.keys(FIVE).filter((id) => !s.chats[id]);
    if (at < 0 || ids.length === 0) return {};
    const chats = Object.fromEntries(ids.map((id, n): [string, Chat] => [id, { id, project: 0, name: FIVE[id].name, who: FIVE[id].who, ws: "checkout-flow", state: "ended", news: true, doing: `Finished ${6 + n * 4} min ago`, context: 31 + n * 6, ...(FIVE[id].bare ? { here: true } : { edited: FIVE[id].files[0].file, committed: !FIVE[id].loose }) }]));
    return { texts: REFUND, versions: [{ id: "five", at: Date.now() - 24 * 60_000, says: "Before \"Write down how a refund works\"", chat: "0:9105", files: ["refund.md"], texts: {}, left: 3 }], chats: { ...s.chats, ...chats }, order: [...s.order.slice(0, at), ...ids, ...s.order.slice(at)] };
  });
}

/** Every file of a chat's work, on its branch or in the folder itself. */
export const changesOf = (s: S, chat: Chat, onBranch: (name: string) => Changed[]): Changed[] => { const branch = branchOf(chat)?.name; return branch ? onBranch(branch) : chat.here ? changedHere(s, chat) : []; };
/** Any other finished chat: what its branch changed, and no more than purlis saw. */
export function pieceOf(chat: Chat, changed: Changed[]): Piece {
  if (isFolder(get()) && !FIVE[chat.id]) return { proof: { is: changed.length ? "nothing" : "no file" }, files: changed, bare: chat.here, says: changed.length ? `The change is in ${changed.map((one) => one.file).join(", ")}${chat.here ? ", in this folder" : ", on this chat's own branch"}. Read it, or tell me what to do next.` : "I read it and wrote what I found in the terminal. No file had to change." };
  return FIVE[chat.id] ?? { proof: { is: changed.length ? "none ran" : "no file" }, files: changed, says: changed.length ? "I changed what you asked for. Nothing was tried yet." : "I read it and wrote what I found in the terminal. No file had to change." };
}
const CODE = /\.(ts|tsx|js|rs|py|go|css)$/;
const some = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;
/** One honest sentence, and the same shorter for its row. No triangle where nothing that runs was changed (take.md, change 1). */
export function sentenceOf(piece: Piece): { says: string; short: string; warn: boolean } {
  const n = piece.proof.n ?? 0, code = piece.files.some((one) => CODE.test(one.file));
  // Only texts changed: no test could have run, so none is spoken of (build 163, point 6).
  if (!code && piece.files.length > 0 && ["nothing", "none ran"].includes(piece.proof.is)) return { says: `${some(manyIn(piece), "file")} changed while this chat worked`, short: "", warn: false };
  switch (piece.proof.is) {
    case "failed": return { says: "npm test failed", short: "Tests failed", warn: true };
    case "none ran": return { says: "npm test ran no tests", short: "No tests ran", warn: true };
    case "after": return { says: `${some(n, "edit")} came after npm test passed`, short: `${some(n, "edit")} after the tests`, warn: true };
    case "skipped": return { says: `npm test passed, ${some(n, "test")} skipped`, short: `${some(n, "test")} skipped`, warn: true };
    case "passed": return { says: "npm test passed after the last edit", short: "Tests passed", warn: false };
    case "unknown": return { says: "npm test ended without an error", short: "Tests ended", warn: false };
    case "no file": return { says: "No file changed", short: "No file changed", warn: false };
    default: return { says: "No tests ran", short: "No tests ran", warn: false };
  }
}
/** The second line of its row: what it brought while it is to read; afterwards only work that is nowhere else (189, point 8). */
export function rowSays(s: S, chat: Chat): { says: string; warn?: boolean } | undefined {
  if (chat.state === "working") return undefined;
  if (chat.news && FIVE[chat.id]) { const { short, warn } = sentenceOf(FIVE[chat.id]); return short ? { says: short, warn } : undefined; }
  return !chat.news && ((FIVE[chat.id]?.loose && !chat.committed) || chat.loose) && !finOf(s, chat.id).merged ? { says: "Unsaved work", warn: true } : undefined;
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
  setTimeout(() => { document.querySelector<HTMLElement>(`[data-pane="${to}"] .fw`)?.focus({ preventScroll: true }); document.querySelector(`[data-view="chats"] [data-row="${to}"]`)?.scrollIntoView({ block: "nearest" }); }, 60);
  return true;
}
/** Read. Nothing is merged, pushed or removed. `byKey`: a failed test stops the key, never the button. */
export function doneWith(id: string, piece: Piece, byKey = false): string | undefined {
  const s = get(), chat = s.chats[id], fin = finOf(s, id);
  if (!isFinished(chat)) { goNext(id); return undefined; }
  if (fin.comments.length > 0 || fin.words?.trim()) return fin.comments.length ? `Send or remove your ${some(fin.comments.length, "comment")} first.` : "Send or remove your words first.";
  if (byKey && piece.proof.is === "failed" && fin.since === undefined) { putFin(id, { on: "changes", shown: true }); return "npm test failed. The button goes on, the key does not."; }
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
  putFin(id, { comments: says === "" ? rest : one.id ? all.map((two) => (two.id === one.id ? { ...two, says } : two)) : [...all, { ...one, id: `c${++made}`, says }] });
};
const messageOf = (fin: Fin) => [fin.words?.trim(), ...fin.comments.map((one, at) => `${at + 1}. ${one.file}, ${one.line.slice(2).trim()}: ${one.says}`)].filter(Boolean).join("\n");
/** All of it as one message. A chat at work gets it when its turn ends, never as the answer to an ask. */
export function send(id: string, piece: Piece) {
  const s = get(), fin = finOf(s, id), chat = s.chats[id];
  if ((!fin.comments.length && !fin.words?.trim()) || heldBack(s, chat)) return;
  if (["working", "needs"].includes(chat.state)) return putFin(id, { held: true });
  const commits = /\bcommit\b/i.test(fin.words ?? "") && !chat.here && !chat.committed;
  const sent = fin.comments, message = messageOf(fin), files = fin.since ?? piece.files;
  if (s.result?.undo) set({ result: null });
  putFin(id, { asked: [fin.words?.trim(), sent.length ? some(sent.length, "comment") : ""].filter(Boolean).join(", and "), comments: [], sent, words: "", held: false, read: undefined, clash: false, since: undefined, newer: undefined, seen: clock(), on: "changes" });
  wrote(id, message, true);
  // The change that is read stands still: what comes meanwhile is one line in the bar.
  setTimeout(() => { if (sent.length > 0 && get().chats[id]?.state === "working") putFin(id, { newer: files.filter((one) => sent.some((two) => two.file === one.file)) }); }, 3000);
  setTimeout(() => {
    const now = finOf(get(), id);
    if (get().chats[id]?.state !== "working") return;
    // The last of three commented lines stays as it was: purlis says so, and never "solved".
    const kept = sent.length > 1 ? sent.length - 1 : sent.length, back = sent.map((one, at): Comment => ({ ...one, is: one.line[0] === "-" ? "gone" : at < kept ? "changed" : "same" }));
    const since = files.flatMap((one): Changed[] => {
      const mine = back.filter((two) => two.file === one.file && two.is !== "same");
      return mine.length === 0 ? [] : [{ file: one.file, hunks: one.hunks.filter((each) => mine.some((two) => two.hunk === each.id)).map((each) => ({ ...each, id: `${each.id}s`, lines: each.lines.filter((line) => line[0] !== "-").flatMap((line) => { const by = mine.find((two) => two.line === line); return by ? [`- ${line.slice(2)}`, `+ ${line.slice(2)} // ${by.says.slice(0, 48)}`] : [`  ${line.slice(2)}`]; }) })) }];
    });
    putFin(id, { sent: back, since, newer: undefined, all: false, says: commits ? `Committed ${some(piece.loose ?? files.length, "file")} on this chat's branch. Nothing is pushed.` : sent.length === 0 ? "I did what you wrote. No line you see here had to change." : kept === sent.length ? "I changed the lines you commented on, and ran npm test again: it passed." : `I changed ${kept} of the ${sent.length} lines. The last one I left: changing it would break the export.` });
    set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "ended", news: true, doing: "Finished just now", ...(commits ? { committed: true } : {}) } } }));
    if (now.held) setTimeout(() => send(id, piece), 400);
  }, 6000);
}
/** A comment whose line is still in sight stands at it, on either side of what changed. */
export const at = (all: readonly Comment[], file: string, hunk: Hunk, line: string) => all.filter((one) => one.file === file && one.hunk === hunk.id.replace(/s$/, "") && (one.line === line || (line[0] === "+" && line.startsWith(`+ ${one.line.slice(2)} // `))));
export const branchName = (chat: Chat) => branchOf(chat)?.name;
