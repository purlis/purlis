// PROTOTYPE (#10909), throwaway: never merged. The project you are in, as the rail's first icon: its letters on a square
// filled with its colour. Rested on it opens every project over the list; pressed it stays open. Nothing moves for it.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { Check, Plus, Search } from "lucide-react";
import type { Theme } from "../../src/theme/theme";
import { TextField } from "../../src/ui/field/Field";
import { Shape } from "../calm/Shape";
import { tinted } from "../calm/themes";
import { projectsOf, say, set, toTerminal, type S } from "./store";
import { useAll, useLook } from "./ui";

const OPENS = 150, CLOSES = 300, MANY = 12;
/** The theme draws two of its hues almost grey, to keep them apart from a state's: a whole square of one is given back some colour. */
const OWN: [string, number?][] = [["blue"], ["green"], ["orange", 62], ["purple"], ["pink", 345], ["teal"], ["yellow"]];
const initials = (name: string) => (name.includes("-") ? name.split("-").filter((one) => one !== "the").slice(0, 2).map((one) => one[0]).join("") : name[0]).toUpperCase();

/** Letters light or dark, whichever stands out more: against any colour one of the two has 4.5 to 1. */
const pen = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
function lettersOn(colour: string) {
  pen.fillStyle = colour;
  pen.fillRect(0, 0, 1, 1);
  const [r, g, b] = [...pen.getImageData(0, 0, 1, 1).data].map((one) => one / 255).map((one) => (one <= 0.04045 ? one / 12.92 : ((one + 0.055) / 1.055) ** 2.4));
  const light = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return (light + 0.05) / 0.05 >= 1.05 / (light + 0.05) ? "black" : "white";
}
const fillOf = (theme: Theme, at: number): CSSProperties => {
  const [name, hue] = OWN[at % OWN.length], is = tinted(theme, name, ["accent.base"])["--accent-base"];
  const colour = hue === undefined ? is : `oklch(from ${is} l max(c, 0.1) ${hue})`;
  return { "--own": colour, "--own-letters": lettersOn(colour) } as CSSProperties;
};
const waitsIn = (s: S, at: number) => s.asks.filter((one) => one.project === at).length;

export function ProjectIcon() {
  const s = useAll();
  const { theme } = useLook();
  const names = projectsOf(s);
  const fills = useMemo(() => names.map((_, at) => fillOf(theme, at)), [theme, names.length]);
  const [open, setOpen] = useState<false | "rested" | "pressed">(false);
  const [asked, setAsked] = useState("");
  const [at, setAt] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const icon = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const timer = useRef(0);
  const soon = (to: boolean, ms: number) => {
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen((was) => (to ? was || "rested" : was === "rested" ? false : was)), ms);
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  const inside = () => panel.current?.contains(document.activeElement) === true;
  const close = (back = false) => { clearTimeout(timer.current); if (back && inside()) icon.current?.focus(); setOpen(false); setAsked(""); };
  useLayoutEffect(() => {
    if (!open) return undefined;
    const box = icon.current!.getBoundingClientRect();
    setAt({ x: box.right + 8, y: box.top });
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); close(true); } };
    const press = (event: PointerEvent) => { const on = event.target as Node; if (!panel.current?.contains(on) && !icon.current?.contains(on)) close(); };
    addEventListener("keydown", key, true); addEventListener("pointerdown", press, true);
    return () => { removeEventListener("keydown", key, true); removeEventListener("pointerdown", press, true); };
  }, [open]);
  // Pressed, it has the keyboard: the field where there is one, else the project you are in.
  useEffect(() => { if (open === "pressed") panel.current?.querySelector<HTMLElement>('input, [aria-selected="true"], [role="option"]')?.focus(); }, [open]);
  if (names.length === 0) return null;
  const away = names.map((name, one) => [name, one === s.project ? 0 : waitsIn(s, one)] as const).filter(([, n]) => n > 0);
  const total = away.reduce((sum, [, n]) => sum + n, 0);
  const label = [names[s.project], ...away.map(([name, n], one) => `${n} ${one === 0 ? (n === 1 ? "ask waits" : "asks wait") : ""} in ${name}`.replace("  ", " "))].join(", ");
  const shown = names.map((name, one) => [name, one] as const).filter(([name]) => name.toLowerCase().includes(asked.trim().toLowerCase()));
  const go = (to: number) => { close(); set({ project: to, openAsk: null }); toTerminal(); };
  const keys = (event: React.KeyboardEvent) => {
    const all = [...panel.current!.querySelectorAll<HTMLElement>('[role="option"], .w-project-add')];
    const now = all.indexOf(document.activeElement as HTMLElement);
    const field = (event.target as Element).matches("input");
    const to = event.key === "ArrowDown" ? all[(now + 1) % all.length] : event.key === "ArrowUp" ? all[(now <= 0 ? all.length : now) - 1]
      : !field && event.key === "Home" ? all[0] : !field && event.key === "End" ? all.at(-1)
      : !field && event.key.length === 1 && event.key !== " " && !event.metaKey && !event.ctrlKey ? [...all.slice(now + 1), ...all.slice(0, now + 1)].find((one) => one.dataset.name?.toLowerCase().startsWith(event.key.toLowerCase())) : undefined;
    if (field && event.key === "Enter" && shown.length > 0) { event.preventDefault(); return go(shown[0][1]); }
    if (!to) return;
    event.preventDefault();
    to.focus();
  };
  return (
    <span className="w-project-icon" onPointerEnter={(event) => event.pointerType !== "touch" && soon(true, OPENS)} onPointerLeave={() => soon(false, CLOSES)}>
      <button ref={icon} type="button" className="w-project-now" aria-label={label} aria-haspopup="dialog" aria-expanded={open !== false} onClick={() => { clearTimeout(timer.current); setOpen("pressed"); }}>
        <span className="w-own" aria-hidden="true" data-hand={total > 0 || undefined} data-initials={initials(names[s.project])} style={fills[s.project]} />
        {total > 0 && <b><Shape state="needs" alone />{total > 9 ? "9+" : total}</b>}
      </button>
      {open && createPortal(
        <div ref={panel} className="w-project-panel" role="dialog" aria-label="Projects" style={{ left: at.x, top: at.y, maxHeight: `calc(100vh - ${at.y + 16}px)` }} onKeyDown={keys}
          onBlur={(event) => { if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget as Node) && event.relatedTarget !== icon.current) close(); }}>
          {names.length > MANY && <TextField aria-label="Find a project" placeholder="Find a project" size="sm" icon={<Search aria-hidden="true" />} value={asked} onChange={setAsked} />}
          <div role="listbox" aria-label="Projects">
            {shown.map(([name, one]) => {
              const n = waitsIn(s, one), here = one === s.project;
              return (
                <div key={name} role="option" aria-selected={here} data-name={name} tabIndex={here ? 0 : -1} onClick={() => go(one)} onKeyDown={(event) => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); event.stopPropagation(); go(one); } }}>
                  <span className="w-own" aria-hidden="true" data-initials={initials(name)} style={fills[one]} /><span>{name}</span>{" "}
                  {n > 0 && <b><Shape state="needs" alone />{n}<span className="w-only-said"> {n === 1 ? "ask waits" : "asks wait"}</span></b>}{here && <Check aria-hidden="true" />}
                </div>
              );
            })}
          </div>
          {shown.length === 0 && <p>No project is called that.</p>}
          <button type="button" className="w-project-add" onClick={() => { close(true); say("Opening a project is not drawn here"); }}><Plus aria-hidden="true" /><span>Open a project</span></button>
        </div>, document.querySelector(".w-window") ?? document.body)}
    </span>
  );
}
