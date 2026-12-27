// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createContext, useContext, useLayoutEffect, useState, useSyncExternalStore } from "react";
import type { Catalogued, MenuOn, Offer } from "./actions";
import { menuIsEmpty } from "./menuModel";
import { CatalogueMenu } from "./Menus";
import { landSettingsFocus } from "./settings/entering";
import type { RowMenu } from "./ui/list/List";

/**
 * **The catalogue as it stands, for the rows of a long list** (#5615).
 *
 * The catalogue is made anew whenever a chat opens, moves or closes, and a row handed it is drawn
 * again each time, as every other row is: opening one chat among two hundred drew two hundred
 * rows, several times over. A row needs one fact of it, whether its menu has anything in it, and
 * only a menu that is open needs its rows. So the list keeps the catalogue in a store, and each
 * reads its own part: a row is drawn again when that fact changes, an open menu when the
 * catalogue does.
 */
export interface CatalogueStore {
  now: () => Catalogued;
  hear: (tell: () => void) => () => void;
}

/** What rows drawn under no catalogue read: no row has a menu. */
const EMPTY: Catalogued = new Map();
const CatalogueHere = createContext<CatalogueStore>({
  now: () => EMPTY,
  hear: () => () => undefined,
});

/** Its rows read the catalogue the list was last handed. */
export const CatalogueProvider = CatalogueHere.Provider;

/** A store of `offers`, the same one for the life of the list. */
export function useCatalogueStore(offers: Catalogued): CatalogueStore {
  const [kept] = useState(() => {
    let held = offers;
    const told = new Set<() => void>();
    return {
      now: () => held,
      hear: (tell: () => void) => {
        told.add(tell);
        return () => void told.delete(tell);
      },
      hold: (next: Catalogued) => {
        if (Object.is(held, next)) return;
        held = next;
        for (const tell of told) tell();
      },
    };
  });
  // Before the browser paints, so no menu is seen as the catalogue before said it.
  useLayoutEffect(() => kept.hold(offers), [kept, offers]);
  return kept;
}

/** The menu of the row about `on`, or none where the catalogue offers nothing for it. */
export function useCatalogueMenu(
  on: MenuOn,
  onPress: ((offer: Offer) => void) | undefined,
): RowMenu | undefined {
  const { now, hear } = useContext(CatalogueHere);
  const empty = useSyncExternalStore(hear, () => menuIsEmpty(on, now()));
  if (empty || onPress === undefined) return undefined;
  return {
    menu: () => <MenuNow on={on} onPress={onPress} />,
    // A row that went into Settings sent the keyboard there, not back to the row (#1206).
    onClosed: landSettingsFocus,
  };
}

/** An open menu's rows, as the catalogue says them now. */
function MenuNow({ on, onPress }: { on: MenuOn; onPress: (offer: Offer) => void }) {
  const { now, hear } = useContext(CatalogueHere);
  return <CatalogueMenu on={on} offers={useSyncExternalStore(hear, now)} onPress={onPress} />;
}
