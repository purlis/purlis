// PROTOTYPE (#10909), throwaway: never merged. The project you are in, as the rail's first icon: its letters on a square
// filled with its colour. A press opens the others under it, in the rail, as one group: six at most, those that wait first,
// then "+3" with every name and a field. A pointer that rests on it opens nothing.
import { standOf } from "../one/stands";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { Check, Plus, Search } from "lucide-react";
import type { Theme } from "../../src/theme/theme";
import { TextField } from "../../src/ui/field/Field";
import { Shape } from "../calm/Shape";
import { tinted } from "../calm/themes";
import { backIn, projectsOf, set, toTerminal, type S } from "./store";
import { leaveFor } from "./first";
import { colourNow, keptProjects } from "../one/worlds";
import { More, useAll, useLook } from "./ui";
import { groupsOf } from "../one/ways";

const MANY = 12, SHOWN = 6;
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
const waitsIn = (s: S, at: number) => s.asks.filter((one) => one.project === at).length + backIn(s, at).length;

/** The project's own menu: under its square, and at its name in the title bar (70.5). */
export const projectGroups = (s: S, name: string) => groupsOf("project", { name: name }).map((each) => ({ rows: each.rows.filter((row) => !/^Publish/.test(row.says) || !standOf(s).at) })).map((each, nth) => (nth > 0 ? each : { ...each, rows: [each.rows[0], { id: "open", says: "Open a folder…", act: () => leaveFor("pick") }, ...each.rows.slice(1)] }));
export function ProjectIcon() {
  const s = useAll();
  const { theme } = useLook();
  const names = projectsOf(s);
  const first = colourNow(), fills = useMemo(() => names.map((_, at) => fillOf(theme, first + at)), [theme, names.length, first]);
  const [group, setGroup] = useState(false);
  const [open, setOpen] = useState(false);
  const [says, setSays] = useState<{ name: string; x: number; y: number } | null>(null);
  const [asked, setAsked] = useState("");
  const [at, setAt] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const icon = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const rail = useRef<HTMLDivElement>(null);
  const inside = () => panel.current?.contains(document.activeElement) === true;
  const close = (back = false) => { if (back && (inside() || rail.current?.contains(document.activeElement))) icon.current?.focus(); setOpen(false); setGroup(false); setSays(null); setAsked(""); };
  useLayoutEffect(() => {
    if (!group) return undefined;
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); close(true); } };
    const press = (event: PointerEvent) => { const on = event.target as Node; if (!panel.current?.contains(on) && !rail.current?.contains(on)) close(); };
    addEventListener("keydown", key, true); addEventListener("pointerdown", press, true);
    return () => { removeEventListener("keydown", key, true); removeEventListener("pointerdown", press, true); };
  }, [group]);
  // What stands below goes down with it: 150 ms, and comes back the same way.
  const tall = useRef(0);
  useLayoutEffect(() => {
    const on = rail.current, from = tall.current;
    if (!on) return;
    tall.current = on.offsetHeight;
    if (from === 0 || from === tall.current || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    // The room is there at once; what stands below only slides to its place (159, 18).
    const by = from - tall.current, how = { duration: 150, easing: "cubic-bezier(0.2, 0, 0, 1)" };
    for (let one = on.parentElement!.nextElementSibling; one; one = one.nextElementSibling) if (!one.matches(".w-space") && one.getBoundingClientRect().top < innerHeight - 260) one.animate([{ transform: `translateY(${by}px)` }, { transform: "none" }], how);
    for (const one of [...on.children].slice(1)) one.animate([{ opacity: 0 }, { opacity: 1 }], how);
  }, [group]);
  // Pressed, it has the keyboard: the field where there is one, else the project you are in.
  useEffect(() => { if (open) panel.current?.querySelector<HTMLElement>('input, [aria-selected="true"], [role="option"]')?.focus(); }, [open]);
  if (names.length === 0) return null;
  // Every open project: those of this window, and those that were open before it (one/worlds.ts).
  type One = { key: string; name: string; n: number; here: boolean; style: CSSProperties; go: () => void };
  const every: One[] = [...names.map((name, one): One => ({ key: `${one}`, name, n: waitsIn(s, one), here: one === s.project, style: fills[one], go: () => go(one) })),
    ...keptProjects().map((one, at): One => ({ key: `kept${at}`, name: one.name, n: one.waits, here: false, style: fillOf(theme, one.colour), go: () => { close(); one.go(); } }))];
  const away = every.filter((one) => !one.here && one.n > 0);
  const total = away.reduce((sum, { n }) => sum + n, 0);
  const label = [names[s.project], ...away.map(({ name, n }, one) => `${n} ${one === 0 ? (n === 1 ? "ask waits" : "asks wait") : ""} in ${name}`.replace("  ", " "))].join(", ");
  const shown = every.filter(({ name }) => name.toLowerCase().includes(asked.trim().toLowerCase()));
  function go(to: number) { close(); set({ project: to, openAsk: null }); toTerminal(); }
  const keys = (event: React.KeyboardEvent) => {
    const all = [...panel.current!.querySelectorAll<HTMLElement>('[role="option"], .w-project-add')];
    const now = all.indexOf(document.activeElement as HTMLElement);
    const field = (event.target as Element).matches("input");
    const to = event.key === "ArrowDown" ? all[(now + 1) % all.length] : event.key === "ArrowUp" ? all[(now <= 0 ? all.length : now) - 1]
      : !field && event.key === "Home" ? all[0] : !field && event.key === "End" ? all.at(-1)
      : !field && event.key.length === 1 && event.key !== " " && !event.metaKey && !event.ctrlKey ? [...all.slice(now + 1), ...all.slice(0, now + 1)].find((one) => one.dataset.name?.toLowerCase().startsWith(event.key.toLowerCase())) : undefined;
    if (field && event.key === "Enter" && shown.length > 0) { event.preventDefault(); return shown[0].go(); }
    if (!to) return;
    event.preventDefault();
    to.focus();
  };
  const others = every.filter((one) => !one.here).sort((one, two) => Number(two.n > 0) - Number(one.n > 0));
  const here = others.slice(0, SHOWN - 1), rest = others.length - here.length;
  const tell = (name: string) => ({
    onContextMenu: () => setSays(null),
    onPointerEnter: (event: React.PointerEvent<HTMLElement>) => { const box = event.currentTarget.getBoundingClientRect(); setSays({ name, x: box.right + 8, y: box.top + box.height / 2 }); }, onPointerLeave: () => setSays(null),
    onFocus: (event: React.FocusEvent<HTMLElement>) => { if (!event.currentTarget.matches(":focus-visible")) return; const box = event.currentTarget.getBoundingClientRect(); setSays({ name, x: box.right + 8, y: box.top + box.height / 2 }); }, onBlur: () => setSays(null),
  });
  const walk = (event: React.KeyboardEvent) => {
    const to = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (to === undefined || !group) return;
    event.preventDefault();
    const all = [...rail.current!.querySelectorAll<HTMLElement>("button")];
    all[(all.indexOf(document.activeElement as HTMLElement) + to + all.length) % all.length].focus();
  };
  const hand = (n: number) => n > 0 && <b><Shape state="needs" alone />{n > 9 ? "9+" : n}</b>;
  const waits = (name: string, n: number) => (n > 0 ? `${name}, ${n} ${n === 1 ? "ask waits" : "asks wait"}` : name);
  const mine = waitsIn(s, s.project);
  return (
    <div className="w-project-icon">
      <div ref={rail} className="w-project-group" data-open={group || undefined} role="group" aria-label="Projects" onKeyDown={walk}>
        <button ref={icon} type="button" className="w-project-now" aria-label={group ? waits(names[s.project], mine) : label} aria-expanded={group} aria-current="true" {...tell(group ? waits(names[s.project], mine) : label)} onClick={() => { if (group) return close(); setSays(null); setGroup(true); }}>
          <span className="w-own" aria-hidden="true" data-hand={(group && mine > 0) || undefined} data-initials={initials(names[s.project])} style={fills[s.project]} />
          {/* Its own count, and only while every project shows its own. What waits in another one has a place under it (70.8). */}
          {group && hand(mine)}
        </button>
        {/* Its dots stand under it while the projects are open; the second mouse button opens the same menu at any time. */}
        <More label={`More for ${names[s.project]}`} className="w-project-menu" tab={group} groups={projectGroups(s, names[s.project])} />
        {group && here.map((one) => (
          <button key={one.key} type="button" className="w-project-now" aria-label={waits(one.name, one.n)} {...tell(waits(one.name, one.n))} onClick={one.go}>
            <span className="w-own" aria-hidden="true" data-hand={one.n > 0 || undefined} data-initials={initials(one.name)} style={one.style} />
            {hand(one.n)}
          </button>
        ))}
        {group && rest > 0 && <button type="button" className="w-project-now w-project-more" aria-label={rest === 1 ? "1 more project" : `${rest} more projects`} aria-haspopup="dialog" aria-expanded={open} {...tell("Every project")} onClick={() => { const box = rail.current!.getBoundingClientRect(); setAt({ x: box.right + 8, y: box.top }); setSays(null); setOpen(!open); }}>+{rest}</button>}
        {group && <button type="button" className="w-project-now w-project-more" aria-label="Open a project" {...tell("Open a project")} onClick={() => { close(true); leaveFor("welcome"); }}><Plus aria-hidden="true" /></button>}
      </div>
      {every.length > 1 && !group && <div className="w-away">{total > 0 && <button type="button" aria-label={waits(away.length === 1 ? `In ${away[0].name}` : `In ${away.length} other projects`, total)} {...tell(away.map((one) => waits(one.name, one.n)).join(", "))} onClick={() => { setSays(null); setGroup(true); }}><Shape state="needs" alone /><b>{total > 99 ? "99+" : total}</b></button>}</div>}
      {says && !open && createPortal(<span className="w-project-says" aria-hidden="true" style={{ left: says.x, top: says.y }}>{says.name}</span>, document.querySelector(".w-window") ?? document.body)}
      {open && createPortal(
        <div ref={panel} className="w-project-panel" role="dialog" aria-label="Projects" style={{ left: at.x, top: at.y, maxHeight: `calc(100vh - ${at.y + 16}px)` }} onKeyDown={keys}
          onBlur={(event) => { if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget as Node) && !rail.current?.contains(event.relatedTarget as Node)) close(); }}>
          {every.length > MANY && <TextField aria-label="Find a project" placeholder="Find a project" size="sm" icon={<Search aria-hidden="true" />} value={asked} onChange={setAsked} />}
          <div role="listbox" aria-label="Projects">
            {shown.map(({ key, name, n, here, style, go: goes }) => {
              return (
                <div key={key} role="option" aria-selected={here} data-name={name} tabIndex={here ? 0 : -1} onClick={goes} onKeyDown={(event) => { if (event.key === "Enter" || event.key === " ") { event.preventDefault(); event.stopPropagation(); goes(); } }}>
                  <span className="w-own" aria-hidden="true" data-initials={initials(name)} style={style} /><span>{name}</span>{" "}
                  {n > 0 && <b><Shape state="needs" alone />{n}<span className="w-only-said"> {n === 1 ? "ask waits" : "asks wait"}</span></b>}{here && <Check aria-hidden="true" />}
                </div>
              );
            })}
          </div>
          {shown.length === 0 && <p>No project is called that.</p>}
          <button type="button" className="w-project-add" onClick={() => { close(true); leaveFor("welcome"); }}><Plus aria-hidden="true" /><span>Open a project</span></button>
        </div>, document.querySelector(".w-window") ?? document.body)}
    </div>
  );
}
