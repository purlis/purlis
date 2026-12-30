// PROTOTYPE (#10909), throwaway: never merged. How full a chat's context is: one quiet level bar in the pane's head, or in the strip
// where a tab is its pane's head. It opens the chat's one card, by a press, or by a pointer that rests on it.
import { useEffect, useRef } from "react";
import { fullTone, gaugeOf, isCold } from "./data";
import { details, restOn } from "./quiet";
import { useAll } from "./ui";

export function Ring({ id, tab = true }: { id: string; tab?: boolean }) {
  const chat = useAll().chats[id];
  const timer = useRef(0);
  useEffect(() => () => clearTimeout(timer.current), []);
  const gauge = chat && gaugeOf(chat);
  if (!gauge) return null;
  const cold = isCold(gauge);
  return (
    <button
      type="button" className="w-ring" data-tone={fullTone(gauge.full)} tabIndex={tab ? undefined : -1} aria-label={`Context ${gauge.full}% full${cold ? ", cache cold" : ""}. Details of ${chat.name}`}
      onClick={(event) => { clearTimeout(timer.current); details(id, event.currentTarget); }}
      onPointerEnter={(event) => { const on = event.currentTarget; if (event.pointerType !== "touch") timer.current = window.setTimeout(() => restOn(id, on), 400); }}
      onPointerLeave={() => clearTimeout(timer.current)}
    >
      <i className="w-level" aria-hidden="true"><i style={{ inlineSize: `${gauge.full}%` }} /></i>
      <span>{gauge.full}%</span>{cold && <em>cache cold</em>}
    </button>
  );
}
