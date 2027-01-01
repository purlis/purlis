// PROTOTYPE (#10909), throwaway: never merged. What a person typed is never lost: not by a sign-in, Back, Escape or a press
// outside. One rule for every field of every dialog and step; only the act it was typed for lets it go.
import { useState } from "react";

const kept = new Map<string, string>();
/** The fields of one form, by what it is for. Never a secret, and never a name typed to confirm a loss. */
const forms = new Map<string, Record<string, string>>();
export const formOf = (key: string) => forms.get(key) ?? {};
export const keepForm = (key: string, to: Record<string, string> | null) => { if (to === null) forms.delete(key); else forms.set(key, to); };
export function useDraft(key: string, first = "") {
  const [value, setValue] = useState(() => kept.get(key) ?? first);
  // Said only where it came back.
  const [back] = useState(() => (kept.get(key) ?? "").trim() !== "");
  const [touched, touch] = useState(false);
  return {
    value, back: back && !touched && value !== "",
    set: (to: string) => { touch(true); setValue(to); if (to === "") kept.delete(key); else kept.set(key, to); },
    done: () => { kept.delete(key); },
  };
}
/** The app's own rule for a folder's name (`contain::workspace_name`): what is no letter, digit, dot, `_` or `-` becomes `-`, and
 *  it begins with a letter or a digit. Here a run of them is one. Nothing: no letter or digit is left to name a folder by. */
export function folderOf(name: string): string | null {
  const cut = name.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/-{2,}/g, "-").replace(/^[^A-Za-z0-9]+/, "").replace(/[.-]+$/, "").slice(0, 64);
  return cut === "" ? null : cut;
}
/** What it says under the field, and why it cannot be. */
export const folderSays = (name: string, where = "") => { const to = folderOf(name); return name.trim() === "" ? undefined : to ? `Its folder: ${where}${to}` : "Its folder needs a letter or a digit"; };
