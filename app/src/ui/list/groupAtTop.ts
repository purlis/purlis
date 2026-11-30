// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Which group is open at the top of a list drawn in part** (R-452, design UI.9, C96). A list of
 * more than `DRAWN_WHOLE` rows is drawn in part, so a group's line held by CSS `position: sticky`
 * would leave with its group's first rows. There the list sticks no line itself: it tells its
 * caller which group is open at its top (`List`'s `onGroupAtTop`), and the caller pins that
 * group's line. This is the pure part of the telling: which group holds the top line, and a
 * teller that says each change once.
 */

/** Where a group stands in its list, in px along the list's block axis. */
export interface GroupPlace {
  id: string;
  top: number;
  bottom: number;
}

/**
 * **The group open at `line`**: the last group, in place order, whose top is at or above it. A
 * line in the gap after a group's last row is still that group's, since the next one has not
 * begun; a line above every group is no group's.
 */
export function groupAtTop(groups: readonly GroupPlace[], line: number): string | undefined {
  let open: GroupPlace | undefined;
  for (const group of groups) {
    if (group.top <= line && (open === undefined || group.top > open.top)) open = group;
  }
  return open?.id;
}

/** **A teller that says each change once**: it tells `tell` of the group the top reaches, then
 *  nothing until the top reaches another (or none). `tell` is the hearer as it is now. */
export function tellsOnceAGroup(): (
  group: string | undefined,
  tell: (group: string | undefined) => void,
) => void {
  let told: { group: string | undefined } | undefined;
  return (group, tell) => {
    if (told !== undefined && told.group === group) return;
    told = { group };
    tell(group);
  };
}
