// PROTOTYPE (#10905), throwaway: never merged. A side column in two parts, each switched where it
// opens: the icons at the top of the rail are the upper part's, those at its foot the lower part's.
import { useEffect, type CSSProperties, type ReactNode } from "react";
import { ChevronDown, ChevronUp, Ellipsis } from "lucide-react";
import { get, lowOpen, lowsOf, pressEnd, showEnd, moveEnd, set, toggleEnd, type Side } from "./store";
import { awayWaits } from "../one/leaders";
import { VIEWS, viewOf, type View } from "./views";
import { Handle, Icon, More, useAll, useLook } from "./ui";

export type Part = "up" | "low";
const mineOf = (side: Side, part: Part, lows: string[]) => VIEWS.filter((one) => one.side === side && lows.includes(one.id) === (part === "low"));
/** Today's keys (`src/sideKeys.ts`): each view has the same one wherever it lives. */
const KEYS: Record<string, [string, string]> = { chats: ["⌘⇧C", "c"], explorer: ["⌘⇧E", "e"], search: ["⌘⇧F", "f"], repos: ["⌃⇧G", "g"], skills: ["⌘⇧X", "x"], asks: ["⌘⇧I", "i"] };
export function useViewKeys(on: boolean) {
  useEffect(() => {
    if (!on) return undefined;
    const down = (event: KeyboardEvent) => {
      if (!event.shiftKey || event.altKey || !(event.metaKey || event.ctrlKey)) return;
      const id = Object.keys(KEYS).find((one) => KEYS[one][1] === event.key.toLowerCase());
      // Asks' key is the window's own: it goes to the first ask.
      if (id === undefined || id === "asks") return;
      event.preventDefault();
      showEnd(viewOf(id).side, id);
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  }, [on]);
}

/** What the icon says of its part: open, put away (a press brings it back), or another view. */
const litOf = (side: Side, part: Part, id: string, tall: boolean) => {
  const s = get();
  if (s.covered) return undefined;
  if (part === "up" ? s[side].top !== id : s[side].low !== id) return undefined;
  if (s.shut[side]) return "away";
  return part === "up" || lowOpen(s, side, tall) ? "open" : "away";
};
const other = (part: Part): Part => (part === "up" ? "low" : "up");
const SAYS = { up: "Move to the upper part", low: "Move to the lower part" };

/** Dragged from one end to the other: the end that takes it is drawn as a place to drop. */
function drag(event: React.PointerEvent, side: Side, id: string, from: Part) {
  if (event.button !== 0) return;
  const icon = event.currentTarget as HTMLElement;
  const { clientX: x, clientY: y } = event;
  const bar = icon.closest<HTMLElement>(".w-bar")!;
  const to = () => bar.querySelector<HTMLElement>(`.w-end[data-part="${other(from)}"]`);
  let held = false;
  const move = (e: PointerEvent) => {
    if (!held && Math.hypot(e.clientX - x, e.clientY - y) < 6) return;
    held = true;
    bar.dataset.dragging = other(from);
    icon.dataset.held = "";
    icon.style.translate = `${Math.max(-6, Math.min(6, e.clientX - x))}px ${e.clientY - y}px`;
    const box = to()?.getBoundingClientRect();
    if (box && e.clientY > box.top - 24 && e.clientY < box.bottom + 24) bar.dataset.over = "";
    else delete bar.dataset.over;
  };
  const end = (e: Event) => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", end, true);
    removeEventListener("pointercancel", end, true);
    const drop = held && "over" in bar.dataset && e.type === "pointerup";
    delete bar.dataset.dragging; delete bar.dataset.over; delete icon.dataset.held;
    icon.style.removeProperty("translate");
    if (!held) return;
    // The press that ends a drag is not a press on the icon.
    const no = (press: Event) => { press.stopPropagation(); press.preventDefault(); };
    addEventListener("click", no, { capture: true, once: true });
    setTimeout(() => removeEventListener("click", no, true));
    if (drop) moveEnd(side, id, other(from));
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", end, true);
  addEventListener("pointercancel", end, true);
}

/** One end of the rail. */
export function End({ side, part, tall }: { side: Side; part: Part; tall: boolean }) {
  const s = useAll();
  const lows = lowsOf(s, side);
  const mine = mineOf(side, part, lows);
  const more = mine.filter((one) => one.more);
  const may = part === "low" || mine.length > 1;
  const moving = more.find((one) => litOf(side, part, one.id, tall));
  return (
    <div className="w-end" data-part={part} data-open={(part === "low" && !s.covered && !s.shut[side] && s[side].low !== null && (lowOpen(s, side, tall) ? "full" : "line")) || undefined} role="group" aria-label={part === "up" ? "Upper part" : "Lower part"} style={part === "low" ? { "--low": s.low[side] } as CSSProperties : undefined}>
      {mine.filter((one) => !one.more).map((one) => {
        const lit = litOf(side, part, one.id, tall);
        const key = KEYS[one.id]?.[0];
        return (
          <span key={one.id} className="w-view-icon" data-lit={lit} data-view-icon={one.id} onPointerDownCapture={(event) => may && drag(event, side, one.id, part)}>
            <Icon aria-label={one.name} tooltip={key} aria-pressed={lit === "open"} aria-description={one.id === "notices" && s.size.noise && lit !== "open" ? "Something went wrong" : one.id === "updates" && lit !== "open" && awayWaits(s) ? "It says what happened while you were away" : lit === "away" ? "Put away. A press brings it back" : undefined} icon={one.icon} onPress={() => pressEnd(side, one.id)} />
            {one.id === "notices" && s.size.noise && lit !== "open" && <b className="w-dot" />}
            {/* Quiet: it says that something is there, not that something is wrong. */}
            {one.id === "updates" && lit !== "open" && awayWaits(s) && <b className="w-dot" data-calm="" />}
            {/* The second press of the pointer, and ⇧F10. */}
            {may && <More label={`${one.name}: where it opens`} className="w-end-menu" tab={false} groups={[{ rows: [{ id: "move", says: SAYS[other(part)], act: () => moveEnd(side, one.id, other(part)) }] }]} />}
          </span>
        );
      })}
      {more.length > 0 && (
        <span className="w-view-icon" data-lit={moving && litOf(side, part, moving.id, tall)}>
          <More label="More views" icon={<Ellipsis aria-hidden="true" />} groups={[
            { rows: more.map((one) => ({ id: one.id, says: one.name, act: () => showEnd(side, one.id) })) },
            { title: SAYS[other(part)], rows: more.map((one) => ({ id: `move-${one.id}`, says: one.name, act: () => moveEnd(side, one.id, other(part)) })) },
          ]} />
        </span>
      )}
    </div>
  );
}

/** The other way: the lower part switches in its own title line, and the rail has the upper's only. */
export function LowTitle({ side, open }: { side: Side; open: boolean }) {
  const s = useAll();
  const mine = mineOf(side, "low", lowsOf(s, side));
  const now = s[side].low;
  const more = mine.filter((one) => one.more && one.id !== now);
  return (
    <div className="w-low-title" role="group" aria-label="Lower part">
      {mine.filter((one: View) => !one.more || one.id === now).map((one) => (
        <span key={one.id} className="w-view-icon" data-lit={one.id === now ? (open ? "open" : "away") : undefined}>
          {one.id === now
            ? <button type="button" className="w-low-name" aria-expanded={open} onClick={() => toggleEnd(side)}>{one.icon}<span>{one.name}</span></button>
            : <Icon aria-label={one.name} icon={one.icon} onPress={() => pressEnd(side, one.id)} />}
        </span>
      ))}
      <span className="w-space" />
      {more.length > 0 && <More label="More views" groups={[{ rows: more.map((one) => ({ id: one.id, says: one.name, act: () => showEnd(side, one.id) })) }]} />}
      <Icon aria-label={open ? "Fold the lower part" : "Open the lower part"} tooltip="⌘J" icon={open ? <ChevronDown aria-hidden="true" /> : <ChevronUp aria-hidden="true" />} onPress={() => toggleEnd(side)} />
    </div>
  );
}

/** Both parts of a column. `view` draws one. */
export function Parts({ side, tall, view }: { side: Side; tall: boolean; view: (id: string, low: boolean) => ReactNode }) {
  const s = useAll();
  const { choices } = useLook();
  const top = s[side].top!;
  const low = s[side].low;
  const open = lowOpen(s, side, tall);
  const titled = choices.low === "title";
  const name = low && viewOf(low).name;
  return (
    <>
      {view(top, false)}
      {low && open && (
        <Handle label={`Between ${viewOf(top).name} and ${name}`} dir="column" at="low" now={s.low[side] * 100} onReset={() => set((now) => ({ low: { ...now.low, [side]: 0.34 } }))} onMove={(by, box) => set((now) => ({ low: { ...now.low, [side]: Math.min(0.7, Math.max(0.15, now.low[side] - by / box.height)) } }))} />
      )}
      {low && (
        <div className="w-shelf" data-open={open || undefined} data-titled={titled || undefined} style={{ flexBasis: open ? `${s.low[side] * 100}%` : undefined } as CSSProperties}>
          {titled && <LowTitle side={side} open={open} />}
          {open ? view(low, true) : !titled && (
            <button type="button" className="w-low-line" aria-expanded="false" onClick={() => toggleEnd(side)}><span>{name}</span><ChevronUp aria-hidden="true" /></button>
          )}
        </div>
      )}
    </>
  );
}
