// PROTOTYPE (#10905), throwaway: never merged. A side column in two parts, each switched where it
// opens: the icons at the top of the rail are the upper part's, those at its foot the lower part's. They hang on the
// foot and never move as the lower part is dragged or folded; its one line runs through the rail behind them.
import { useRef, type CSSProperties, type ReactNode } from "react";
import { ChevronDown, ChevronUp, Ellipsis } from "lucide-react";
import { firstLow, get, LOW_LEAST, lowOpen, lowShare, pullLow, UP_LEAST, lowsOf, pressEnd, showEnd, moveEnd, toggleEnd, type Side } from "./store";
import { awayWaits } from "../one/leaders";
import { VIEWS, viewOf, type View } from "./views";
import { Icon, More, useAll, useLook } from "./ui";

export type Part = "up" | "low";
/** The lower ones in their own order, the last one lowest: one that is added stands on top of them, so none of them moves. */
const mineOf = (side: Side, part: Part, lows: string[]) => part === "low" ? lows.map(viewOf).filter((one) => one.side === side) : VIEWS.filter((one) => one.side === side && !lows.includes(one.id));
/** Today's keys (`src/sideKeys.ts`): each view has the same one wherever it lives. */
const KEYS: Record<string, [string, string]> = { chats: ["⌘⇧C", "c"], explorer: ["⌘⇧E", "e"], search: ["⌘⇧F", "f"], repos: ["⌃⇧G", "g"], asks: ["⌘⇧I", "i"] };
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
    <div className="w-end" data-part={part} role="group" aria-label={part === "up" ? "Upper part" : "Lower part"}>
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

/** The line over the lower part, as it runs on through the rail. */
export function LowEdge({ side, tall }: { side: Side; tall: boolean }) {
  const s = useAll();
  if (s.covered || s.shut[side] || s[side].low === null) return null;
  return <i className="w-low-edge" aria-hidden="true" data-open={lowOpen(s, side, tall) || undefined} style={{ "--low": lowShare(s, side) } as CSSProperties} />;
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

/** The line over the lower part, to take hold of: open or folded, over the column's whole width. It keeps to the pointer
 *  from where it was taken, so a pull past an end and back is no way lost. */
function LowHandle({ side, label, open }: { side: Side; label: string; open: boolean }) {
  const s = useAll();
  const line = useRef<HTMLDivElement>(null);
  const parts = () => { const column = line.current!.parentElement!.getBoundingClientRect(), shelf = line.current!.nextElementSibling!.getBoundingClientRect(); return { column: column.height, bottom: shelf.bottom, now: shelf.height }; };
  const share = Math.round(lowShare(s, side) * 100);
  return (
    <div
      ref={line} role="separator" tabIndex={0} aria-label={label} aria-orientation="horizontal" aria-valuemin={0} aria-valuemax={100} aria-valuenow={open ? share : 0} aria-valuetext={open ? `The lower part has ${share} percent` : "The lower part is folded"}
      className="w-handle" data-dir="column" data-at="low" onDoubleClick={() => firstLow(side)}
      onKeyDown={(event) => {
        if (event.key === "Enter") { event.preventDefault(); return toggleEnd(side); }
        const { column, now } = parts();
        const step = event.shiftKey ? 48 : 12;
        const to = { ArrowUp: open ? now + step : LOW_LEAST, ArrowDown: now - step, Home: LOW_LEAST, End: column - UP_LEAST }[event.key];
        if (to === undefined || (!open && event.key === "ArrowDown")) return;
        event.preventDefault();
        // An arrow stops at the least; Enter folds.
        pullLow(side, Math.max(LOW_LEAST, to), column);
      }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        const on = event.currentTarget;
        const { column, bottom, now } = parts();
        // Where in the line it was taken.
        const off = event.clientY - (bottom - now), from = event.clientY;
        let moved = false;
        on.setPointerCapture(event.pointerId);
        on.dataset.held = "";
        const move = (e: PointerEvent) => { if (!moved && Math.abs(e.clientY - from) < 2) return; moved = true; pullLow(side, bottom - (e.clientY - off), column); };
        on.addEventListener("pointermove", move);
        on.addEventListener("lostpointercapture", () => { delete on.dataset.held; on.removeEventListener("pointermove", move); }, { once: true });
      }}
    />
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
      {low && <LowHandle side={side} open={open} label={`Between ${viewOf(top).name} and ${name}`} />}
      {low && (
        <div className="w-shelf" data-open={open || undefined} data-titled={titled || undefined} style={{ flexBasis: open ? `${lowShare(s, side) * 100}%` : undefined } as CSSProperties}>
          {titled && <LowTitle side={side} open={open} />}
          {open ? view(low, true) : !titled && (
            <button type="button" className="w-low-line" aria-expanded="false" onClick={() => toggleEnd(side)}><span>{name}</span><ChevronUp aria-hidden="true" /></button>
          )}
        </div>
      )}
    </>
  );
}
