// PROTOTYPE (#10909), throwaway: never merged. The bench: what to look at, and the two questions.
import { useState } from "react";
import type { Look } from "../calm/themes";
import { CASES, KINDS, put, SAID_KIND, showBack, showCase, showFour, showMixed, showNarrow, showNone, showSecond, showThing, showToMove, useMine, type How } from "./world";

declare const __PANES_BUILD__: string;
const LOOKS: [Look, string][] = [["dark", "Dark"], ["light", "Light"], ["dark-high-contrast", "Dark, high contrast"], ["light-high-contrast", "Light, high contrast"]];
/** Every state of the page by a name, for the address (`?see=ended`) and the bench alike. */
export const SEE: Record<string, () => void> = {
  mixed: showMixed, ...Object.fromEntries(KINDS.map((kind) => [kind, () => showThing(kind)])),
  "vault-open": () => { showThing("vault"); put({ vault: "open" }); }, driving: () => { showThing("browser"); put({ driving: true }); },
  "file-changed": () => { showThing("file"); put({ changed: true }); }, "by-hand": () => { showThing("shell"); put({ byHand: true }); },
  none: showNone,
  narrow: () => showNarrow("", "thing:vault", "thing:browser"),
  ...Object.fromEntries((Object.keys(CASES) as How[]).map((how) => [how, () => showCase(how)])),
  ...Object.fromEntries((Object.keys(CASES) as How[]).map((how) => [`beside-${how}`, () => showCase(how, false)])),
  back: () => showBack(), "back-still": () => showBack(true),
  four: () => showFour(["ended", "hibernated", "link-long", "host-turn"]), four2: () => showFour(["gone", "key", "moving", "broke"]),
  "to-move": showToMove, split: () => { showFour(["ended", "hibernated"]); put({ broke: "split" }); }, window: () => put({ broke: "window" }), second: showSecond,
};
const HOLDS: [string, string][] = [["mixed", "A chat, a file and a shell"], ...KINDS.map((kind): [string, string] => [kind, SAID_KIND[kind].replace(/^./, (one) => one.toUpperCase())]), ["vault-open", "Vault, open"], ["driving", "Browser, you drive"], ["file-changed", "File, changed on disk"], ["by-hand", "Shell, an agent started by hand"], ["none", "No workspace yet"], ["narrow", "Narrow panes"]];
const BAD: [string, string][] = [["back", "Eight come back after a launch"], ["four", "Four at rest"], ["four2", "Four more"], ...(Object.keys(CASES) as How[]).map((how): [string, string] => [how, CASES[how].bench]), ["to-move", "Moves at its next pause"], ["split", "Split broke"], ["window", "Window broke"], ["second", "Second lines in Chats"]];

export function Bar({ look, onLook, first }: { look: Look; onLook: (to: Look) => void; first: string }) {
  const [at, setAt] = useState(first);
  const { persona } = useMine();
  const go = (to: string) => { setAt(to); SEE[to](); };
  const pick = (says: string, of: [string, string][]) => (
    <label>{says} <select value={of.some(([id]) => id === at) ? at : ""} onChange={(event) => event.target.value && go(event.target.value)}><option value="">…</option>{of.map(([id, name]) => <option key={id} value={id}>{name}</option>)}</select></label>
  );
  return (
    <aside className="one-bar p-bar" aria-label="Prototype: not part of purlis">
      {pick("A. No chat:", HOLDS)}
      {pick("B. A bad day:", BAD)}
      <button type="button" onClick={() => go(at)}>Again</button>
      <span><b>A persona's tab begins with</b></span>
      <button type="button" aria-pressed={persona === "a"} onClick={() => put({ persona: "a" })}>A a drawing</button>
      <button type="button" aria-pressed={persona === "b"} onClick={() => put({ persona: "b" })}>B its square</button>
      <span className="one-gap" />
      <select aria-label="Look" value={look} onChange={(event) => onLook(event.target.value as Look)}>{LOOKS.map(([id, name]) => <option key={id} value={id}>{name}</option>)}</select>
      <span className="one-build">{__PANES_BUILD__}</span>
    </aside>
  );
}
