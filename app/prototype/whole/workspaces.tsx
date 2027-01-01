// PROTOTYPE (#10909), throwaway: never merged. The pinned workspaces in the title bar, as today's app has them
// (`TitleBarSwitch.tsx`): the one in front, if it is not pinned, is a dashed chip whose press pins it; one control after them
// opens every workspace.
import { projectGroups } from "./projects";
import { sized } from "../one/still";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { ChevronDown, House, Pin, Plus, Search } from "lucide-react";
import { Shape } from "../calm/Shape";
import { tinted } from "../calm/themes";
import { TextField } from "../../src/ui/field/Field";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { COLOURS, PROJECTS, ROOT, WORKSPACES } from "../world";
import { askFor } from "./dialogs";
import { atRoot, goWs, movePin, pinWs, pinsOf, set, waitingIn, workspacesOf, wsOf, type S } from "./store";
import { More, useAll, useLook } from "./ui";
import { goTo } from "../settings/state";
import { groupsOf } from "../one/ways";

const Colour = ({ of }: { of: string }) => {
  const { theme } = useLook();
  const at = WORKSPACES.indexOf(of);
  return <i aria-hidden="true" style={tinted(theme, COLOURS[at] ?? "purple", ["accent.base"]) as CSSProperties} data-none={COLOURS[at] == null || undefined} />;
};
const atWork = (s: S, ws: string) => Object.values(s.chats).filter((one) => one.project === s.project && one.ws === ws && one.state === "working").length;
const saidOf = (one: string, waits: number, works: number) => [one, waits > 0 && `${waits} ${waits === 1 ? "ask waits" : "asks wait"}`, works > 0 && `${works} ${works === 1 ? "chat works" : "chats work"}`].filter(Boolean).join(", ");

/** The project's name, in quiet text: a press opens the project's menu (70.5). */
export function Title() {
  const s = useAll(), name = PROJECTS[s.project];
  return <More label={`More for ${name}`} className="w-title-name" icon={<span className="w-project">{name}</span>} groups={projectGroups(s, name)} />;
}
/** The project itself, first in the row: a place like every workspace beside it, and called the same everywhere. Under Try it has the project's name again. */
export function Root() {
  const s = useAll(), name = PROJECTS[s.project], n = new Map(waitingIn(s)).get(ROOT) ?? 0, says = saidOf(ROOT, n, atWork(s, ROOT));
  return (
    <span className="w-root-slot">
      <Tooltip tip={says}>
        <button type="button" className="w-ws w-root" aria-current={atRoot(s) || undefined} aria-label={says} onClick={() => goWs(ROOT)}>
          <House aria-hidden="true" /><span className="w-root-dot">{n > 0 && <Shape state="needs" alone />}</span><span className="w-root-name">{ROOT}</span><span className="w-root-old" aria-hidden="true">{name}</span>
        </button>
      </Tooltip>
    </span>
  );
}

export function Workspaces() {
  const s = useAll();
  const pins = pinsOf(s), front = wsOf(s), waits = new Map(waitingIn(s));
  const box = useRef<HTMLDivElement>(null);
  const root = atRoot(s), loose = !root && !pins.includes(front);
  const chips = loose ? [...pins, front] : pins;
  const [room, setRoom] = useState(900);
  useLayoutEffect(() => {
    const look = () => setRoom(box.current!.clientWidth);
    look();
    const seen = sized(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  // As many as fit whole, in their order; the one in front always stands.
  const wide = (one: string) => Math.min(196, 36 + one.length * 7.1 + (one === front && loose ? 20 : 0));
  let used = (root ? 0 : wide(front)) + 103;
  const out = new Set(root ? [] : [front]);
  for (const one of chips) {
    if (one === front) continue;
    used += wide(one);
    if (used > room) break;
    out.add(one);
  }
  const more = pins.filter((one) => !out.has(one)).length;
  const unseen = [...waits].filter(([one]) => !out.has(one));
  return (
    <div className="w-workspaces" ref={box} role="group" aria-label="Pinned workspaces">
      {chips.filter((one) => out.has(one)).map((one) => {
        const at = pins.indexOf(one), n = waits.get(one) ?? 0, works = atWork(s, one), dashed = at < 0;
        return (
          <span key={one} className="w-ws-slot">
            <Tooltip tip={dashed ? `Pin ${one}` : `${saidOf(one, n, works)}${at < 9 ? `, ⌘${at + 1}` : ""}`}>
              <button type="button" className="w-ws" data-dashed={dashed || undefined} aria-current={one === front || undefined} aria-label={dashed ? `${saidOf(one, n, works)}, not pinned. Pin it` : saidOf(one, n, works)} onClick={() => (dashed ? pinWs(one) : goWs(one))}>
                {n > 0 ? <Shape state="needs" alone /> : <Colour of={one} />}<span>{one}</span>{dashed && <Plus aria-hidden="true" />}
              </button>
            </Tooltip>
            <More
              label={`More for ${one}`} className="w-ws-menu" tab={false}
              groups={[
                { rows: [{ id: "pin", says: dashed ? "Pin" : "Unpin", act: () => pinWs(one) }, ...(at > 0 ? [{ id: "left", says: "Move left", act: () => movePin(one, -1) }] : []), ...(at >= 0 && at < pins.length - 1 ? [{ id: "right", says: "Move right", act: () => movePin(one, 1) }] : [])] },
                { rows: [{ id: "colour", says: "Its look, in Settings", act: () => goTo("workspace.appearance") }, { id: "fork", says: `Fork ${one}…`, act: () => askFor({ is: "workspace", from: one }) }] },
                ...groupsOf("workspace", { name: one }),
              ]}
            />
          </span>
        );
      })}
      <All more={more} unseen={unseen} />
    </div>
  );
}

/** "2 more" and its chevron, or the chevron alone where every pin stands: every workspace, with a field, its pins, a new one last. */
function All({ more, unseen }: { more: number; unseen: [string, number][] }) {
  const s = useAll();
  const button = useRef<HTMLButtonElement>(null), panel = useRef<HTMLDivElement>(null);
  const [asked, setAsked] = useState("");
  const [at, setAt] = useState({ x: 0, y: 0 });
  const open = s.allWs, front = wsOf(s), pins = pinsOf(s), waits = new Map(waitingIn(s));
  const was = useRef<Element | null>(null);
  const close = (back: boolean) => {
    set({ allWs: false });
    if (back) requestAnimationFrame(() => (was.current instanceof HTMLElement && was.current.isConnected ? was.current : button.current)?.focus());
  };
  const words = asked.toLowerCase().split(/\s+/).filter(Boolean);
  const all = workspacesOf(s);
  const shown = [...pins, ...all.filter((one) => !pins.includes(one))].filter((one) => words.every((word) => one.toLowerCase().includes(word)));
  useLayoutEffect(() => {
    if (!open) return setAsked("");
    was.current = document.activeElement;
    const box = button.current!.getBoundingClientRect();
    setAt({ x: Math.max(8, Math.min(box.left, innerWidth - 328)), y: box.bottom + 6 });
  }, [open]);
  useEffect(() => {
    if (!open) return undefined;
    panel.current?.querySelector("input")?.focus();
    const press = (event: globalThis.PointerEvent) => { const on = event.target as Node; if (!panel.current?.contains(on) && !button.current?.contains(on)) set({ allWs: false }); };
    addEventListener("pointerdown", press, true);
    return () => removeEventListener("pointerdown", press, true);
  }, [open]);
  const keys = (event: KeyboardEvent) => {
    if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); return close(true); }
    if (event.key === "Enter" && event.target instanceof HTMLInputElement) { event.preventDefault(); if (shown[0]) goWs(shown[0]); return; }
    const to = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    const rows = [...panel.current!.querySelectorAll<HTMLElement>(".w-all-go, .w-project-add")];
    const on = document.activeElement as HTMLElement;
    const next = rows.indexOf(on.closest(".w-all-row")?.querySelector<HTMLElement>(".w-all-go") ?? on) + to;
    if (next < 0) panel.current!.querySelector("input")?.focus(); else rows[Math.min(rows.length - 1, next)]?.focus();
  };
  return (
    <>
      <Tooltip tip="Every workspace, ⌥⌘P">
        <button ref={button} type="button" className="w-ws w-ws-all" aria-label={[more > 0 ? `${more} more, every workspace` : "Every workspace", ...unseen.map(([one, n]) => `${n} ${n === 1 ? "ask waits" : "asks wait"} in ${one}`)].join(", ")} aria-haspopup="dialog" aria-expanded={open} onClick={() => (open ? close(false) : set({ allWs: true }))}>
          {more > 0 && <span>{more} more</span>}{unseen.length > 0 && <Shape state="needs" alone />}<ChevronDown aria-hidden="true" />
        </button>
      </Tooltip>
      {open && createPortal(
        <div ref={panel} className="w-project-panel w-all-ws" role="dialog" aria-label="Workspaces" style={{ left: at.x, top: at.y, maxHeight: `calc(100vh - ${at.y + 16}px)` }} onKeyDown={keys} onBlur={(event) => { const to = event.relatedTarget as Node | null; if (to && !event.currentTarget.contains(to) && !button.current?.contains(to)) set({ allWs: false }); }}>
          <TextField aria-label="Find a workspace" placeholder="Find a workspace" size="sm" icon={<Search aria-hidden="true" />} value={asked} onChange={setAsked} />
          <div className="w-all-rows" role="group" aria-label="Every workspace">
            {shown.map((one) => {
              const n = waits.get(one) ?? 0, works = atWork(s, one), pinned = pins.includes(one);
              return (
                <div key={one} className="w-all-row" data-on={one === front || undefined}>
                  <button type="button" className="w-all-go" aria-current={one === front || undefined} aria-label={saidOf(one, n, works)} onClick={() => goWs(one)}><Colour of={one} /><span>{one}</span>{n > 0 ? <b><Shape state="needs" alone />{n}</b> : works > 0 && <small>{works} at work</small>}</button>
                  <button type="button" className="w-all-pin" aria-pressed={pinned} aria-label={`Pin ${one}`} onClick={() => pinWs(one)}><Pin aria-hidden="true" /></button>
                </div>
              );
            })}
          </div>
          {shown.length === 0 && <p>No workspace is called that.</p>}
          <button type="button" className="w-project-add" onClick={() => { set({ allWs: false }); askFor({ is: "workspace" }); }}><Plus aria-hidden="true" /><span>New workspace…</span></button>
        </div>, document.querySelector(".w-window") ?? document.body)}
    </>
  );
}
