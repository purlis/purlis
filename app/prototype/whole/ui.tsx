// PROTOTYPE (#10905), throwaway: never merged. Small shared pieces of this window.
import { createContext, useContext, useSyncExternalStore, type ComponentProps, type ReactNode, useRef } from "react";
import { Ellipsis } from "lucide-react";
import type { Theme } from "../../src/theme/theme";
import { IconButton } from "../../src/ui/button/Button";
import { Menu, MenuItem, MenuSection, MenuTrigger } from "../../src/ui/menu/Menu";
import { get, listen, type S } from "./store";
import type { Choices } from "./versions";

export const useAll = (): S => useSyncExternalStore(listen, get);
export const Look = createContext<{ theme: Theme; choices: Choices; two: boolean }>(null as never);
export const useLook = () => useContext(Look);
/** What another prototype puts in this window's place for a part (#10907). Empty, D is as it was. */
export type Slots = {
  hand?: ReactNode; gear?: ReactNode; over?: ReactNode; saved?: ReactNode; main?: ReactNode; foot?: ReactNode;
  asks?: (groups: Group[]) => ReactNode; pane?: (id: string) => ReactNode; showAsks?: () => void;
};
export const Slot = createContext<Slots>({});
export const useSlot = () => useContext(Slot);

/** A quiet icon: 28 square, 16 drawn, its name in the shared tooltip. */
export const Icon = (props: ComponentProps<typeof IconButton>) => <IconButton size="md" variant="ghost" {...props} />;

export type Row = { id: string; says: string; act: () => void; danger?: boolean; key?: string; lead?: ReactNode; end?: ReactNode };
export type Group = { title?: string; rows: Row[] };
/** ⋯ and its rows, in groups. */
export function More({ label, groups, icon, className, tab }: { label: string; groups: Group[]; icon?: ReactNode; className?: string; tab?: boolean }) {
  const rows = groups.flatMap((one) => one.rows);
  return (
    <span className={className}>
      <MenuTrigger>
        <Icon aria-label={label} icon={icon ?? <Ellipsis aria-hidden="true" />} excludeFromTabOrder={tab === false} />
        <Menu aria-label={label} onAction={(key) => rows.find((one) => one.id === key)?.act()}>
          {groups.filter((one) => one.rows.length > 0).map((group, at) => (
            <MenuSection key={at} title={group.title} aria-label={group.title ?? "Actions"}>
              {group.rows.map((one) => (
                <MenuItem key={one.id} id={one.id} variant={one.danger ? "danger" : "default"} shortcut={one.key} textValue={one.says}>{one.lead ? <span className="w-menu-chat">{one.lead}<span dir="auto">{one.says}</span></span> : one.says}</MenuItem>
              ))}
            </MenuSection>
          ))}
        </Menu>
      </MenuTrigger>
    </span>
  );
}

/** A handle between two parts: dragged, or moved with the arrows; two presses put it back. */
export function Handle({ label, dir, at, onMove, onReset, now }: {
  label: string; dir: "row" | "column"; at?: string; onMove: (by: number, box: DOMRect, from: number) => void; onReset?: () => void; now: number;
}) {
  const across = dir === "row";
  // A drag outlives the draw it started in, so each step asks for the newest `onMove`.
  // It tells the whole way from where it was taken, so a pull past an end and back is no way lost.
  const latest = useRef(onMove);
  latest.current = onMove;
  return (
    <div
      role="separator" tabIndex={0} aria-label={label} aria-orientation={across ? "vertical" : "horizontal"} aria-valuenow={Math.round(now)}
      className="w-handle" data-dir={dir} data-at={at} onDoubleClick={onReset}
      onKeyDown={(event) => {
        const by = { ArrowLeft: across ? -16 : 0, ArrowRight: across ? 16 : 0, ArrowUp: across ? 0 : -16, ArrowDown: across ? 0 : 16 }[event.key];
        if (!by) return;
        event.preventDefault();
        onMove(by, event.currentTarget.parentElement!.getBoundingClientRect(), now);
      }}
      onPointerDown={(event) => {
        event.preventDefault();
        const handle = event.currentTarget;
        const box = handle.parentElement!.getBoundingClientRect();
        const start = across ? event.clientX : event.clientY, from = now;
        handle.setPointerCapture(event.pointerId);
        handle.dataset.held = "";
        const move = (e: PointerEvent) => {
          const to = across ? e.clientX : e.clientY;
          latest.current(to - start, box, from);
        };
        handle.addEventListener("pointermove", move);
        handle.addEventListener("lostpointercapture", () => {
          delete handle.dataset.held;
          handle.removeEventListener("pointermove", move);
        }, { once: true });
      }}
    />
  );
}
/** The hand's own number: true, up to three figures' worth. */
export const upTo99 = (n: number) => (n > 99 ? "99+" : String(n));
export const nine = (n: number) => (n > 9 ? "9+" : String(n));
/** One of a few that fill the line: equal parts, over the full width of what holds them. */
export function Parts<T extends string>({ label, parts, now, choose, className = "" }: { label: string; parts: readonly (readonly [T, string])[]; now: T; choose: (to: T) => void; className?: string }) {
  return (
    <div className={`w-parts ${className}`} role="group" aria-label={label}>
      {parts.map(([id, says]) => <button key={id} type="button" className="w-seg" aria-pressed={now === id} onClick={() => choose(id)}><span>{says}</span></button>)}
    </div>
  );
}
export const Pick = ({ on, says, act }: { on: boolean; says: string; act: () => void }) => (
  <button type="button" className="w-pick" aria-pressed={on} onClick={act}>{says}</button>
);
