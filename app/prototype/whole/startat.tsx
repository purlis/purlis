// PROTOTYPE (#10909), throwaway: never merged. Where a new chat works: a repo and a branch, chosen in the form and in an empty tab (160 M3).
import { alsoHere } from "./folder";
import { Select } from "../../src/ui/select/Select";
import { REPOS } from "../world";
import { BRANCHES, branchOf, worksOn, type Chat, type StartsAt } from "./data";
import { frontOf, get, wsOf } from "./store";

let last: StartsAt = { repo: "storefront", from: "main", own: true };
export const keepPlace = (to: StartsAt) => { last = to; };
/** The repo of the row in hand: one in Repos, else the one the chat in front works in, else the last. */
export function placeInHand(on: Element | null = document.activeElement): StartsAt {
  const row = on?.closest<HTMLElement>('[data-view="repos"] [data-row]')?.dataset.row, s = get();
  const chat = s.chats[on?.closest<HTMLElement>('[data-view="chats"] [data-row]')?.dataset.row ?? frontOf(s) ?? ""];
  const repo = row?.split("/")[0] ?? (chat ? chat.at?.repo ?? worksOn(chat)?.[0] : undefined);
  return repo && REPOS.includes(repo) ? { repo, from: repo === last.repo ? last.from : "main", own: last.own } : last;
}
/** The branches chats made since: the same name in Repos, Changes and the chat's card. */
export const madeIn = (repo: string, chats: Record<string, Chat>) => Object.values(chats).filter((one) => one.at?.repo === repo && one.at.own && one.name !== "New chat" && one.edited).map((one) => branchOf(one)!);

/** The same two choices, each a picker of its own, for the row on the new chat page. Nothing has gone away where there is one answer only. */
export function PlacePicks({ value, onChange }: { value: StartsAt; onChange: (to: StartsAt) => void }) {
  const { first } = get();
  const pick = (label: string, now: string, options: { value: string; label: string }[], to: (one: string) => void) => <div key={label} className="dg-field"><span aria-hidden="true">{label}</span><Select aria-label={label} value={now} options={options} onValueChange={to} /></div>;
  if (first?.code === "folder") return pick("Works in", value.apart ? "apart" : "here", [{ value: "here", label: "The folder itself" }, { value: "apart", label: "A branch of its own" }], (to) => onChange({ ...value, own: to === "apart", from: "main", apart: to === "apart" }));
  if (first && !(first.code === "repo" || first.code === "added")) return null;
  const repos = first?.repo ? [first.repo] : REPOS, now = repos.includes(value.repo) ? value : { ...value, repo: repos[0], from: "main" };
  const names = ["main", ...(BRANCHES[now.repo] ?? []).map((one) => one.name)];
  return <>
    {pick("Repo", now.repo, repos.map((one) => ({ value: one, label: one })), (repo) => onChange({ repo, from: "main", own: now.own }))}
    {pick("Branch", `${now.own ? "new" : "on"}/${now.from}`, [...names.map((one) => ({ value: `new/${one}`, label: `New, from ${one}` })), ...names.map((one) => ({ value: `on/${one}`, label: `On ${one} itself` }))], (to) => onChange({ repo: now.repo, own: to.startsWith("new/"), from: to.slice(to.indexOf("/") + 1) }))}
  </>;
}
/** What the choice costs, in one line, where it costs something. */
export function placeWarns(value: StartsAt): string {
  const s = get(), { first } = s, others = alsoHere(s);
  if (first?.code === "folder") return value.apart ? "Your folder gets its change when you merge it." : others.length ? `“${others[0].name}”${others.length > 1 ? ` and ${others.length - 1} more work` : " works"} in this folder now. Two at once can write over each other.` : "";
  if (first && !(first.code === "repo" || first.code === "added")) return "No repo yet, so it can't change code.";
  return value.own ? "" : `It shares ${value.from} with every chat there. Nothing keeps their changes apart.`;
}
export const inWs = () => `In ${wsOf(get())}`;
