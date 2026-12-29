// PROTOTYPE (#10905), throwaway: never merged. The bar that switches versions: striped, square and
// in the system's own font, like `calm/bar.ts`, so nobody takes it for the product.
import { useEffect, useState } from "react";
import { LOOK_SWITCH } from "../calm/bar";
import type { Look } from "../calm/themes";
import { arrive } from "./store";
import { CHOICES, VERSIONS, type Choices, type V } from "./versions";

const KEYS = ["d", "today", "a", "b", "c"] as const;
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
    // ⌥1 to ⌥5 from anywhere; ⌥0 puts the bar away and brings it back.
    const down = (event: KeyboardEvent) => {
      if (!event.altKey || !event.code.startsWith("Digit")) return;
      const at = Number(event.code.slice(5));
      if (at > 5) return;
      event.preventDefault();
      if (at === 0) setShut((was) => !was);
      else pick(KEYS[at - 1]);
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  });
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
