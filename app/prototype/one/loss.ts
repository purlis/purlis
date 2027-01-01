// PROTOTYPE (#10909), throwaway: never merged. "A question is made of facts, not of a sentence": what a folder holds that is nowhere
// else, as the core would return it, and a word for every one of them. A fact without words does not compile; `null` is a fact too:
// it could not be read. "Nothing is lost" comes only from a reading that is whole and empty.
import type { Listed } from "./mends";

export type Loss = {
  /** Files that are not committed. */ loose: string[] | null;
  /** Paths git ignores. */ ignored: string[] | null;
  /** Repos inside the folder, with their own history. */ inside: string[] | null;
  /** Commits made on no branch. */ orphans: string[] | null;
  /** What git keeps for this folder alone. */ kept: string[] | null;
};
type Say = { some: (n: number) => string; /** That it goes, as the heading of a question says it. */ goes: (n: number) => string; unread: string };
const many = (n: number, one: string, more = `${one}s`) => `${n} ${n === 1 ? one : more}`;
export const SAYS: Record<keyof Loss, Say> = {
  loose: { some: (n) => `${many(n, "file")} not committed`, goes: (n) => (n === 1 ? "goes for good" : "go for good"), unread: "which files are not committed" },
  ignored: { some: (n) => `${many(n, "path")} git ignores`, goes: (n) => (n === 1 ? "goes too" : "go too"), unread: "which files git ignores there" },
  inside: { some: (n) => `${many(n, "repo")} inside it, with all history,`, goes: (n) => (n === 1 ? "goes too" : "go too"), unread: "whether another repo is inside it" },
  orphans: { some: (n) => `${many(n, "commit")} on no branch`, goes: (n) => (n === 1 ? "is lost" : "are lost"), unread: "whether it has commits on no branch" },
  kept: { some: () => "What git keeps for this folder alone", goes: () => "goes too", unread: "what git keeps for this folder alone" },
};
/** For the check: one fact is dropped, and the check must see it. */
const PLANT = new URLSearchParams(location.search).get("plant") === "ignored";
const KEYS = Object.keys(SAYS) as (keyof Loss)[];

/** What the sample folders hold; under Try every folder holds everything, could not be read, or holds nothing. */
export type Holds = "sample" | "everything" | "unread" | "nothing";
const NONE = { ignored: [], inside: [], orphans: [], kept: [] };
const SAMPLE: Record<string, Partial<Loss>> = { "basket-survives-a-reload": { ignored: [".env.local", "dist/"] }, "search-shards": { ignored: ["node_modules/"] } };
const ALL = { ignored: [".env.local", "dist/"], inside: ["vendor/price-rules, 14 commits"], orphans: ["3f9c2ab Try the old order of the rules", "a07be51 Count the parcels twice"], kept: ["A rebase that stopped half way"] };
export const lossOf = (holds: Holds, name: string, loose: string[]): Loss =>
  ({ loose, ...(holds === "everything" ? ALL : holds === "unread" ? { ...NONE, ignored: null, kept: null } : holds === "nothing" ? NONE : { ...NONE, ...SAMPLE[name] }) });

/** Every fact that holds something, as a list with its own name. */
export const lossLists = (loss: Loss, but: (keyof Loss)[] = [], goes = true): Listed[] =>
  KEYS.filter((key) => !but.includes(key) && !(PLANT && key === "ignored") && loss[key]?.length).map((key) => ({ label: goes ? `${SAYS[key].some(loss[key]!.length)} ${SAYS[key].goes(loss[key]!.length)}` : SAYS[key].some(loss[key]!.length).replace(/,$/, ""), rows: loss[key]!.map((text) => ({ text })) }));
/** What could not be read, in one line. */
export const unreadSays = (loss: Loss): string[] => {
  const all = KEYS.filter((key) => loss[key] === null).map((key) => SAYS[key].unread);
  return all.length ? [`purlis could not read ${all.length < 2 ? all[0] : `${all.slice(0, -1).join(", ")} and ${all.at(-1)}`}. Whatever is there goes too.`] : [];
};
export const isNothing = (loss: Loss) => KEYS.every((key) => loss[key]?.length === 0);

/** A commit by its number: invented, the same one each time. */
export const headOf = (name: string) => {
  let out = "";
  for (let at = 0, n = 2166136261; out.length < 40; at += 1) { for (const one of `${name}${at}`) n = Math.imul(n ^ one.charCodeAt(0), 16777619) >>> 0; out += n.toString(16).padStart(8, "0"); }
  return out.slice(0, 40);
};
/** The issue a branch closes, and the repos whose main takes merges through a queue. */
export const CLOSES: Record<string, number> = { "basket-survives-a-reload": 12, "split-invoices": 31 };
export const QUEUES = ["ledger-service"];
