// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The keyboard shortcuts** (#2921, spec #2897 N25): the cheat sheet, generated from the key
 * registry (`registry.ts`), so it can never say a key the window does not answer, nor leave one
 * out. Opened from the palette's *Keyboard shortcuts* row and by its key (⌘/, Ctrl+/ off a Mac),
 * in a view tab of its own.
 *
 * - **No title of its own** (the operator's ruling of 2026-10-24, #3147): the tab is its name, so
 *   the view starts with its filter, on the ground its chosen tab joins.
 * - **The list family**: the registry's groups as the list's sections, one row an act, its words
 *   then where it applies and its key at the end (the `shortcut` part). Over seven rows, so a
 *   filter stands over it, which finds an act by its words or its key.
 * - **This keyboard's keys**: a Mac's on a Mac, the Ctrl ones elsewhere.
 * - **What a window key stands back for**: a terminal, a browser being driven, and Settings while
 *   it covers the work (the `settings` yield, #10000).
 */
import { useCallback, useMemo } from "react";
import { onAMac } from "../tabKeys";
import { List, ListRow, ListRowSection } from "../ui/list/List";
import { ListFilter, noMatchSaid, useListFilter } from "../ui/list/ListFilter";
import { RowDescription, RowLabel, RowShortcut } from "../ui/list/Row";
import { SHORTCUTS_TITLE } from "../tabs";
import { switcherKeySaid } from "../switcherKey";
import { GROUPS, SHORTCUTS, spokenKeys, type Scope, type Shortcut } from "./registry";

/** Where an act applies, as its row says it: nothing for the whole window. */
const placeSaid = (mac: boolean): Readonly<Record<Scope, string>> => ({
  window: "",
  palette: "In the palette",
  finder: `In ${switcherKeySaid(mac)}'s files`,
  dialog: "In a dialog",
  menu: "In a menu",
  tab: "On a focused tab",
  row: "On a focused row",
  // A terminal's keys work in any pane that has one, a shell's too (#6483); a key only a
  // chat answers says so with its own `place`.
  terminal: "In a pane",
  editor: "In an editor",
  form: "In a form",
  view: "In a view tab",
});

/** Where a window key is kept from it, as its row says it (#6824). */
const KEPT_SAID = "Not in a terminal or a browser you drive";
/** A window key that acts on nothing while Settings covers the work (the `settings` yield,
 *  #10000, spec #9987), as its row says it. */
const NOT_IN_SETTINGS = "Not in Settings";
/** One kept by both: short, so the act's own words beside it stay whole (#10008). */
const KEPT_BY_BOTH = "Not in a terminal, a browser you drive or Settings";

/** One row of the sheet: an act, its key on this keyboard, and where it applies. */
export interface SheetRow {
  id: string;
  does: string;
  keys: string;
  where: string;
  group: Shortcut["group"];
}

/** **The sheet's rows**, from the registry, for this keyboard: every act it has a key for. */
export function sheetRows(mac: boolean, entries: readonly Shortcut[] = SHORTCUTS): SheetRow[] {
  const platform = mac ? "mac" : "other";
  return entries.flatMap((one) => {
    const said = one.said(mac);
    if (said === "" || (one.kind !== "path" && one.chords[platform].length === 0)) return [];
    const also = one.alsoSaid?.(mac) ?? [];
    const off = !mac && one.yields.includes("terminal-off-mac");
    // Kept by whatever has the keyboard as a terminal does (`CHAT_KEYBOARD`): any terminal pane,
    // a shell's too, and a browser being driven (#6824).
    const terminal = one.yields.includes("terminal") || off;
    const settings = one.yields.includes("settings");
    const kept =
      terminal && settings ? KEPT_BY_BOTH : terminal ? KEPT_SAID : settings ? NOT_IN_SETTINGS : "";
    return [
      {
        id: one.id,
        does: one.does,
        keys: [said, ...also].join(" · "),
        where: one.whereSaid ?? (placeSaid(mac)[one.where] || kept),
        group: one.group,
      },
    ];
  });
}

const SHORTCUT = { one: "shortcut", many: "shortcuts" };

/** **The view tab**: the filter, then the registry's groups. */
export function ShortcutsView({ mac = onAMac() }: { mac?: boolean }) {
  const rows = useMemo(() => sheetRows(mac), [mac]);
  const nameOf = useCallback((row: SheetRow) => `${row.does} ${row.keys} ${row.where}`, []);
  const { query, setQuery, shown } = useListFilter(rows, nameOf);
  return (
    // Named once, by its list: the view's pane is named by its tab.
    <div className="shortcuts-view" data-testid="shortcuts-view">
      <ListFilter
        noun={SHORTCUT}
        total={rows.length}
        query={query}
        onQuery={setQuery}
        controls="shortcuts-list"
      />
      {shown.length === 0 ? (
        <p className="none" role="status">
          {noMatchSaid(SHORTCUT, query)}
        </p>
      ) : (
        <List id="shortcuts-list" aria-label={SHORTCUTS_TITLE} className="shortcuts-list">
          {GROUPS.map((group) => {
            const inIt = shown.filter((row) => row.group === group);
            if (inIt.length === 0) return null;
            return (
              <ListRowSection key={group} id={group} title={group}>
                {inIt.map((row) => (
                  <ListRow key={row.id} id={row.id} textValue={row.does}>
                    <RowLabel>{row.does}</RowLabel>
                    {row.where !== "" && <RowDescription>{row.where}</RowDescription>}
                    <RowShortcut keys={row.keys} heard spoken={spokenKeys(row.keys, mac)} />
                  </ListRow>
                ))}
              </ListRowSection>
            );
          })}
        </List>
      )}
    </div>
  );
}
