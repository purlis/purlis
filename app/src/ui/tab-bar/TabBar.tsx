// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The tab bar** (#10099, the phone design's "Navigation"): the places of a phone app, side by
 * side along the bottom of the screen (the phone's Inbox and Chats), a member of the tabs family.
 * A screen draws its places from this and never writes the bar by hand (`purlis/tabs-family`).
 *
 * - **Each tab is a way to a place**, not a tab of a panel: a place keeps its own stack of
 *   screens, which the owner holds, so the bar is a `nav` of links on React Aria's `Link`, the
 *   place you are in marked `aria-current="page"`. A screen reader hears "Inbox, current page".
 * - **Pressing the tab you are in is said too** (`onSelect` with the chosen id): its owner takes
 *   it back to that place's first screen, as iOS's tab bar does.
 * - **A count on a tab's icon** describes the tab and is no part of its name (as a page tab's
 *   count is): heard as its sentence after the name. Past 99 it says 99+, and no count is drawn
 *   at 0.
 * - **Its frame does not grow with the text**: at least 49 px over the safe area under it, a
 *   26 px icon and a count at least 20 px high, as iOS's own bar does. Its words are the words'
 *   floor (`--font-size-xs`), since the type guard keeps every size on the scale, so they grow
 *   with the text where iOS's stop at 11 points. Each tab is a target at least 44 px each way.
 * - **The tabs fill the bar**, the safe area under it included, so a pressed tab's ground has no
 *   margin of the bar around it (#10128).
 * - **The chosen tab** is told by its icon and its words in the accent, which changes a colour
 *   only, so no tab moves; a press is shown, a hover is not (a phone has none).
 * - **Drawn by its parts**: `data-scope="tab-bar"` with `data-part` `bar`, `tab` (React Aria's
 *   state attributes on it), `icon`, `label` and `count`. `tab-bar.css` draws the defaults and
 *   a theme's parts reach the same attributes (`purlis theme parts`).
 */
import { useId, type ReactNode } from "react";
import { Link as AriaLink } from "react-aria-components";
import { countShown } from "../tabs/PageTabs";

/** **One place on the tab bar**: its id, its words, its icon, and what its count says. */
export interface BarTab {
  id: string;
  label: string;
  /** Its icon, 26 px, hidden from a reader: the words are its name. */
  icon: ReactNode;
  /** How many wait there (the Inbox's asks), on its icon; nothing is drawn at 0. */
  count?: number;
  /** What a screen reader hears for the count ("2 asks wait for you"); the number when left
   *  out. */
  countSaid?: string;
}

/** **One tab**: its icon with its count on it, and its words under the icon. */
function TabBarItem({
  tab,
  chosen,
  onPress,
}: {
  tab: BarTab;
  chosen: boolean;
  onPress: () => void;
}) {
  const said = useId();
  const count = tab.count ?? 0;
  const counted = count > 0;
  return (
    <AriaLink
      data-scope="tab-bar"
      data-part="tab"
      aria-current={chosen ? "page" : undefined}
      // The chosen place, keyed as every family's chosen state is (`tab-bar.css`, the theme's
      // `selected`).
      data-selected={chosen || undefined}
      aria-describedby={counted ? said : undefined}
      onPress={onPress}
    >
      <span data-scope="tab-bar" data-part="icon" aria-hidden="true">
        {tab.icon}
        {counted && (
          <span data-scope="tab-bar" data-part="count">
            {countShown(count)}
          </span>
        )}
      </span>
      <span data-scope="tab-bar" data-part="label">
        {tab.label}
      </span>
      {counted && (
        <span id={said} hidden>
          {tab.countSaid ?? String(count)}
        </span>
      )}
    </AriaLink>
  );
}

/**
 * **A phone app's places, along the bottom of its screen.** `onSelect` is told each press, the
 * chosen tab's included.
 */
export function TabBar({
  label,
  tabs,
  selected,
  onSelect,
}: {
  /** What the bar is called (`aria-label`): "Places". */
  label: string;
  tabs: readonly BarTab[];
  /** The id of the place you are in: the owner's. */
  selected: string;
  /** A tab was pressed: another place, or the one you are in (back to its first screen). */
  onSelect: (id: string) => void;
}) {
  return (
    <nav aria-label={label} data-scope="tab-bar" data-part="bar">
      {tabs.map((tab) => (
        <TabBarItem
          key={tab.id}
          tab={tab}
          chosen={tab.id === selected}
          onPress={() => onSelect(tab.id)}
        />
      ))}
    </nav>
  );
}
