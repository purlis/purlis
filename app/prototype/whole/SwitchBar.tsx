// PROTOTYPE (#10905), throwaway: never merged. The bar that switches versions: striped, square and
// in the system's own font, like `calm/bar.ts`, so nobody takes it for the product.
import { useEffect, useState } from "react";
import { LOOK_SWITCH } from "../calm/bar";
import type { Look } from "../calm/themes";
import { arrive } from "./store";
import { CHOICES, VERSIONS, type Choices, type V } from "./versions";

const PICKS = ["a", "b", "c", "was"] as const;
const PICK_SAYS = { was: "As D was", a: "A Hug", b: "B Ring", c: "C Piece" };
const SHORT = { pitch: "Rows", icons: "Squares", tight: "", low: "Lower view's icons", signs: "Memory and Skills", work: "Working", tabs: "Tabs" } as const;
const KEYS = ["m", "d", "today", "a", "b", "c"] as const;
export function SwitchBar({ v, look, choices, scene, onVersion, onLook, onChoice }: {
  v: V; look: Look; choices: Choices; scene: string; onVersion: (to: V) => void; onLook: (to: Look) => void; onChoice: (key: keyof Choices, to: string) => void;
}) {
  const [more, setMore] = useState(false);
  const [shut, setShut] = useState(false);
  const leave = (change: Record<string, string | null>) => {
    const to = new URL(location.href);
    for (const [key, value] of Object.entries(change)) if (value === null) to.searchParams.delete(key); else to.searchParams.set(key, value);
    location.assign(to);
  };
  const pick = (one: (typeof KEYS)[number]) => (one === "today" ? leave({ v: null, look: "today" }) : onVersion(one));
  useEffect(() => {
    // ⌥1 to ⌥6 the versions, ⌥7 to ⌥9 the selections, from anywhere; ⌥0 puts the bar away and brings it back.
    const down = (event: KeyboardEvent) => {
      if (!event.altKey || !event.code.startsWith("Digit")) return;
      const at = Number(event.code.slice(5));
      event.preventDefault();
      if (at === 0) setShut((was) => !was);
      else if (at > 6) onChoice("pick", PICKS[at - 7]);
      else pick(KEYS[at - 1]);
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  });
  const sheet = new URLSearchParams(location.search).has("sheet");
  if (shut) return null;
  return (
    <div className="proto-bar" role="toolbar" aria-label="Prototype: not part of purlis">
      {more && (
        <div className="proto-more">
          {(Object.entries(CHOICES) as [keyof Choices, { says: string; options: Record<string, string> }][]).map(([key, one]) => (
            <label key={key}>{one.says}
              <select value={choices[key]} onChange={(event) => onChoice(key, event.target.value)}>
                {Object.entries(one.options).map(([value, says]) => <option key={value} value={value}>{says}</option>)}
              </select>
            </label>
          ))}
        </div>
      )}
      <div>
        <b>Selected</b>
        {PICKS.map((one, at) => <button key={one} type="button" aria-pressed={choices.pick === one} title={at < 3 ? `⌥${at + 7}` : undefined} onClick={() => onChoice("pick", one)}>{PICK_SAYS[one]}</button>)}
        {(["pitch", "icons", "tight", "low", "signs", "work", "tabs"] as const).map((key) => (
          <label key={key}>{SHORT[key]} <select aria-label={CHOICES[key].says} value={choices[key]} onChange={(event) => onChoice(key, event.target.value)}>
            {Object.entries(CHOICES[key].options).map(([value, says]) => <option key={value} value={value}>{says}</option>)}
          </select></label>
        ))}
        <button type="button" aria-pressed={sheet} onClick={() => leave({ sheet: sheet ? null : "1" })}>Every state</button>
      </div>
      <div>
        {KEYS.map((one, at) => (
          <button key={one} type="button" aria-pressed={one === v} title={`⌥${at + 1}`} onClick={() => pick(one)}>{one === "today" ? "Today" : VERSIONS[one].name}</button>
        ))}
        <select aria-label="Theme" value={look} onChange={(event) => onLook(event.target.value as Look)}>
          {LOOK_SWITCH.options.map(([value, says]) => <option key={value} value={value}>{says}</option>)}
        </select>
        <select aria-label="Scene" value={scene} onChange={(event) => leave({ scene: event.target.value })}>
          {["busy", "calm", "one", "empty"].map((one) => <option key={one}>{one}</option>)}
        </select>
        <button type="button" onClick={arrive}>An ask arrives</button>
        <button type="button" aria-expanded={more} onClick={() => setMore(!more)}>Mix parts</button>
        <button type="button" title="⌥0 brings it back" onClick={() => setShut(true)}>Hide</button>
      </div>
    </div>
  );
}
