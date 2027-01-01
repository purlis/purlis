// PROTOTYPE (#10909), throwaway. Where a project stands: one value with four states (attack 44). The title bar, Settings, Save, Publish and the page before
// opening read it, and none of them writes a sentence of its own.
import type { S } from "../whole/store";
export type Stand = { is: "here" | "private" | "public" | "came"; /** Its address, where saves go. */ at?: string; /** In the title bar. */ title: string; /** In full. */ says: string; /** Who reads what a save sends. */ reads: string };
const HOSTS: Record<string, string> = { "github.com": "GitHub", "gitlab.com": "GitLab" };
/** `git@github.com:acme/thing.git` and `https://github.com/acme/thing` are one place. */
export const plainAt = (address: string) => address.trim().replace(/^[a-z]+:\/\//, "").replace(/^[\w.-]+@/, "").replace(":", "/").replace(/(\.git)?\/*$/, "");
export function standOf(s: Pick<S, "published" | "first" | "local">): Stand {
  const on = (is: Stand["is"], at: string, title: string, reads: string, came = ""): Stand => ({ is, at, title, reads, says: `${came || "It is at"} ${at}. Saves push there. ${reads[0].toUpperCase()}${reads.slice(1)}.` });
  if (s.published) return s.published.open ? on("public", s.published.at, `Public on ${s.published.on}`, "everyone can read it") : on("private", s.published.at, `Private on ${s.published.on}`, "only you and those you invite can read it");
  if (s.first?.cloned) { const at = s.first.from ?? "github.com/acme/team-thing"; return on("came", at, `From ${HOSTS[at.split("/")[0]] ?? at.split("/")[0]}`, "whoever can read it there reads what you save", "It came from"); }
  if (s.local || s.first) return { is: "here", title: "Only on this Mac", says: "It is only on this Mac.", reads: "" };
  return on("private", "github.com/acme/lantern", "Private on GitHub", "only your team can read it");
}
/** What a save does, before its yes and after. */
export const saveSays = (to: Stand) => (to.at ? `committed and pushed to ${to.at}. ${to.reads[0].toUpperCase()}${to.reads.slice(1)}` : "committed on this Mac. Nothing is pushed");
export const savedSays = (to: Stand, files: string) => (to.at ? `Saved ${files} and pushed to ${to.at}` : `Saved ${files} on this Mac`);
