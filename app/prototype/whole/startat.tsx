// PROTOTYPE (#10909), throwaway: never merged. Where a new chat works: a repo and a branch, chosen in the form and in an empty tab (160 M3).
import { alsoHere } from "./folder";
import { useState } from "react";
import { ChevronDown } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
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
export const placeSays = ({ repo, from, own }: StartsAt) => (own ? `New branch from ${from}, in ${repo}` : `On ${from}, in ${repo}`);
/** The branches chats made since: the same name in Repos, Changes and the chat's card. */
export const madeIn = (repo: string, chats: Record<string, Chat>) => Object.values(chats).filter((one) => one.at?.repo === repo && one.at.own && one.name !== "New chat" && one.edited).map((one) => branchOf(one)!);

/** One line that says it; pressed, its two choices stand under it. */
export function StartsAtChoice({ value, onChange }: { value: StartsAt; onChange: (to: StartsAt) => void }) {
  const [open, setOpen] = useState(false);
  const { first } = get();
  if (first?.code === "folder") return <InFolder value={value} onChange={onChange} />;
  if (first && !(first.code === "repo" || first.code === "added")) return <p className="dg-place">No repo yet, so it can't change code.</p>;
  const repos = first?.repo ? [first.repo] : REPOS;
  const now = repos.includes(value.repo) ? value : { ...value, repo: repos[0], from: "main" };
  const names = ["main", ...(BRANCHES[now.repo] ?? []).map((one) => one.name)];
  const [how, from] = [now.own ? "new" : "on", now.from];
  return (
    <div className="dg-place">
      <Button inline variant="ghost" aria-expanded={open} aria-label={`${placeSays(now)}. Change`} onPress={() => setOpen(!open)}><span className="dg-place-says" dir="auto">{placeSays(now)}</span><ChevronDown aria-hidden="true" /></Button>
      {open && <div className="dg-two">
        <div className="dg-field"><span aria-hidden="true">Repo</span><Select aria-label="Repo" value={now.repo} options={repos.map((one) => ({ value: one, label: one }))} onValueChange={(repo) => onChange({ repo, from: "main", own: now.own })} /></div>
        <div className="dg-field"><span aria-hidden="true">Branch</span><Select aria-label="Branch" value={`${how}/${from}`} options={[...names.map((one) => ({ value: `new/${one}`, label: `New, from ${one}` })), ...names.map((one) => ({ value: `on/${one}`, label: `On ${one} itself` }))]} onValueChange={(to) => onChange({ repo: now.repo, own: to.startsWith("new/"), from: to.slice(to.indexOf("/") + 1) })} /></div>
      </div>}
      {!now.own && <small>It shares {now.from} with every chat there. Nothing keeps their changes apart.</small>}
    </div>
  );
}
/** In a folder without a repo a chat works in the folder itself; a branch of its own is there for who picks it. */
function InFolder({ value, onChange }: { value: StartsAt; onChange: (to: StartsAt) => void }) {
  const s = get(), [open, setOpen] = useState(false), others = alsoHere(s), apart = value.apart === true;
  const says = apart ? "On a branch of its own" : "In the folder itself";
  return (
    <div className="dg-place">
      <Button inline variant="ghost" aria-expanded={open} aria-label={`${says}. Change`} onPress={() => setOpen(!open)}><span className="dg-place-says">{says}</span><ChevronDown aria-hidden="true" /></Button>
      {open && <div className="dg-field"><Select aria-label="Where it works" value={apart ? "apart" : "here"} options={[{ value: "here", label: "In the folder itself" }, { value: "apart", label: "On a branch of its own" }]} onValueChange={(to) => onChange({ ...value, own: to === "apart", from: "main", apart: to === "apart" })} /></div>}
      {apart ? <small>Your folder gets its change when you merge it.</small> : others.length > 0 && <small role="status">“{others[0].name}”{others.length > 1 ? ` and ${others.length - 1} more` : ""} {others.length > 1 ? "work" : "works"} in this folder now. Two at once can write over each other.</small>}
    </div>
  );
}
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
