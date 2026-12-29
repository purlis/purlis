// PROTOTYPE (#10905), throwaway: never merged. ⌘K: everything that is one step away, by name.
import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { frontOf, get, moveView, openChat, pressView, say, set, showAsks, split, startChat, stopAll, stopChat, toggleLow, workspacesOf } from "./store";
import { VIEWS } from "./views";

export function Palette() {
  const [asked, setAsked] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const back = useRef(document.activeElement as HTMLElement | null);
  const s = get();
  const front = frontOf(s);
  const all: [string, string, () => void][] = [
    ["Open Asks", "⌘⇧I", showAsks],
    ["New chat", "", startChat],
    ...(front ? ([
      ["Split to the right", "", () => split(front, "row")], ["Split below", "", () => split(front, "column")], ["Stop this chat", "", () => stopChat(front)],
    ] as [string, string, () => void][]) : []),
    ["Show or hide the lower view", "⌘J", () => toggleLow("left")],
    ...VIEWS.flatMap((one): [string, string, () => void][] => [
      [`Show ${one.name}`, "", () => s[one.side].top !== one.id && pressView(one.side, one.id)],
      ...(one.id === "asks" ? [] : [[`Show ${one.name} below`, "", () => moveView(one.side, one.id, "low")] as [string, string, () => void]]),
    ]),
    ["Mark all updates read", "", () => say("All updates are read")], ["Snooze all asks", "", () => say("Snoozed for an hour")],
    ["Clear finished chats", "", () => say("Finished chats cleared from the list")], ["Copy the project's path", "", () => say("Copied the path")],
    [s.stopped === null ? "Stop everything" : "Start everything again", "", stopAll],
    ...workspacesOf(s).map((one): [string, string, () => void] => [`Go to ${one}`, "Workspace", () => set({ ws: { ...s.ws, [s.project]: one } })]),
    ...Object.values(s.chats).filter((one) => one.project === s.project).map((one): [string, string, () => void] => [one.name, one.ws, () => openChat(one.id)]),
  ];
  const shown = all.filter(([says]) => says.toLowerCase().includes(asked.toLowerCase())).slice(0, 60);
  const close = () => {
    set({ palette: false });
    back.current?.focus();
  };
  const run = (one: (typeof all)[number] | undefined) => {
    if (one === undefined) return;
    close();
    one[2]();
  };
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at]);
  return (
    <div className="w-scrim" onPointerDown={(event) => event.target === event.currentTarget && close()}>
      <div className="w-palette" role="dialog" aria-modal="true" aria-label="Do anything">
        <label><Search aria-hidden="true" />
          <input
            // eslint-disable-next-line jsx-a11y/no-autofocus
            autoFocus role="combobox" aria-expanded="true" aria-controls="w-found" aria-activedescendant={`w-found-${at}`} aria-label="Do anything" placeholder="Do or find anything" value={asked}
            onChange={(event) => { setAsked(event.target.value); setAt(0); }}
            onKeyDown={(event) => {
              if (event.key === "Escape") return close();
              if (event.key === "Tab") return event.preventDefault();
              if (event.key === "Enter") return run(shown[at]);
              const to = { ArrowDown: 1, ArrowUp: -1 }[event.key];
              if (to === undefined) return undefined;
              event.preventDefault();
              return setAt((at + to + shown.length) % Math.max(1, shown.length));
            }}
          />
        </label>
        <div role="listbox" id="w-found" aria-label="Found" ref={list}>
          {shown.map((one, n) => (
            <div key={n} id={`w-found-${n}`} role="option" aria-selected={n === at} onPointerMove={() => n !== at && setAt(n)} onClick={() => run(one)}><span>{one[0]}</span><span>{one[1]}</span></div>
          ))}
          {shown.length === 0 && <p className="w-empty">Nothing is called that.</p>}
        </div>
      </div>
    </div>
  );
}
