// PROTOTYPE (#10909), throwaway: never merged. How full a chat's context is: one quiet level bar in the pane's head, or in the strip
// where a tab is its pane's head, once it is worth a look. It opens the chat's one card by a press.
import { fullTone, gaugeOf, isCold } from "./data";
import { details } from "./quiet";
import { useAll } from "./ui";

/** Under this it stands in Details only. */
const SHOWS_FROM = 70;
export function Ring({ id, tab = true }: { id: string; tab?: boolean }) {
  const chat = useAll().chats[id];
  const gauge = chat && gaugeOf(chat);
  if (!gauge || gauge.full < SHOWS_FROM) return null;
  const cold = isCold(gauge);
  return (
    <button
      type="button" className="w-ring" data-tone={fullTone(gauge.full)} tabIndex={tab ? undefined : -1} aria-label={`Context ${gauge.full}% full${cold ? ", cache cold" : ""}. Details of ${chat.name}`}
      onClick={(event) => details(id, event.currentTarget)}
    >
      <i className="w-level" aria-hidden="true"><i style={{ inlineSize: `${gauge.full}%` }} /></i>
      <span>{gauge.full}%</span>{cold && <em>cache cold</em>}
    </button>
  );
}
