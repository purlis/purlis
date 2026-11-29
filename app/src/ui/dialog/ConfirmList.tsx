// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The confirm list** (#8118, #5212's list; D0.6, D4.20, D15.4; design UI.4, UI.7, UI.8): what
 * every act that removes or clears folders opens first. A dialog of the family with a title, a
 * description and two lists: **Goes**, largest first, each folder with its repo, its branch's
 * fate and its size; **Stays**, each folder with its reason. The footer says the summary, then
 * Cancel and a main button named for the act.
 *
 * - **Each list is one Tab stop** (the list family's `List`): ↑ ↓ Home End move through its
 *   items. Its box shows seven; while more are below, "N more: scroll the list" is its last
 *   line, an item the keys reach, and the focus on it brings the next items into sight. A
 *   caller's group heads are drawn over their items and the keys pass over them.
 * - **The main button waits for its answer**: unavailable from its press until the act answers,
 *   so a second press does nothing; and unavailable when nothing goes.
 * - **Closed, the keyboard goes back** to what opened it; with that gone, to the next of the
 *   places its caller names (its tile's filter, then its list), and only ever to one with a name.
 *
 * Nothing opens it yet: phase 2's U5 and phase 4's U10 will.
 */
import {
  memo,
  useContext,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useNowDate } from "../../rowClock";
import { List, ListRow, ListRowSection } from "../list/List";
import { RowDescription, RowHeard, RowLabel, RowTrail } from "../list/Row";
import { Dialog } from "./Dialog";
import {
  BRANCH_DELETED,
  BRANCH_KEPT,
  CHANGED,
  CHANGED_SAID,
  GOES,
  NOTHING_GOES,
  STAYS,
  WAITING,
  goesInOrder,
  moreSaid,
  sizeWords,
  summarySaid,
  type Going,
  type Staying,
} from "./confirmWords";

export interface ConfirmListProps {
  /** The act's question, its line under it, and its verb: the act's own (UI.8). */
  title: string;
  description: ReactNode;
  act: string;
  /** What goes, in any order: drawn largest first, sizes not known last. */
  goes: readonly Going[];
  /** What stays, drawn in the order given. */
  stays: readonly Staying[];
  /** The bytes that come back, `du`'s figure (D22.3), and how many of `goes` are not measured. */
  bytes: number;
  unmeasured: number;
  /** The act, on the main button: the list waits for its answer. */
  onAct: () => Promise<unknown>;
  /** Cancel, Esc. */
  onClose: () => void;
  /**
   * Where the keyboard goes as the list closes when what opened it is gone, in order: the
   * caller's next place (its tile's filter), then its list.
   */
  returnTo?: readonly (() => HTMLElement | null)[];
}

/** How many items a list's box shows. */
const IN_SIGHT = 7;

/** Whether `element` has words a reader names it by. */
function named(element: Element): boolean {
  const label = element.getAttribute("aria-label")?.trim();
  if (label) return true;
  const by = element.getAttribute("aria-labelledby");
  if (by) {
    const words = by
      .split(/\s+/)
      .map((id) => element.ownerDocument.getElementById(id)?.textContent?.trim() ?? "")
      .join("");
    if (words) return true;
  }
  return (element.textContent?.trim() ?? "") !== "";
}

/** Whether the keyboard is on something named now, not the page. */
function onSomethingNamed(): boolean {
  const at = document.activeElement;
  return at !== null && at !== document.body && named(at);
}

export function ConfirmList({
  title,
  description,
  act,
  goes,
  stays,
  bytes,
  unmeasured,
  onAct,
  onClose,
  returnTo = [],
}: ConfirmListProps) {
  const [waiting, setWaiting] = useState(false);
  // Made once for the lists it is given, so a press draws no item again.
  const going = useMemo<Item[]>(
    () => goesInOrder(goes).map((one) => ({ ...one, going: true })),
    [goes],
  );
  const staying = useMemo<Item[]>(() => stays.map((one) => ({ ...one, going: false })), [stays]);
  // Held apart from the state, so a press in the same moment as the first is not a second act.
  const out = useRef(false);
  const press = () => {
    if (out.current || goes.length === 0) return;
    out.current = true;
    setWaiting(true);
    const back = () => {
      out.current = false;
      setWaiting(false);
    };
    onAct().then(back, back);
  };
  const nothing = goes.length === 0;
  const hint = nothing ? NOTHING_GOES : waiting ? WAITING : undefined;
  return (
    <Dialog
      title={title}
      description={description}
      onClose={onClose}
      summary={summarySaid({ goes: goes.length, stays: stays.length, bytes, unmeasured })}
      main={{
        children: act,
        onPress: press,
        isDisabled: hint !== undefined,
        tooltip: hint,
      }}
      afterClose={() => {
        // What opened it took the keyboard back, if it could (`Dialog`'s own return).
        if (onSomethingNamed()) return;
        for (const find of returnTo) {
          const place = find();
          if (place === null || !place.isConnected || !named(place)) continue;
          place.focus();
          // A list hands the keyboard to its row.
          if (place.contains(document.activeElement)) return;
        }
      }}
    >
      <div data-scope="confirm-list" data-part="lists">
        {goes.length > 0 && <Items head={GOES} items={going} />}
        {stays.length > 0 && <Items head={STAYS} items={staying} />}
      </div>
    </Dialog>
  );
}

type Item = (Going & { going: true }) | (Staying & { going: false });

/** The rows of the list that are items, in their order: no head, not the "N more" line. */
const itemRows = (list: HTMLElement) => [
  ...list.querySelectorAll<HTMLElement>('[role="row"][data-confirm-item]'),
];

/** Where the box's sight ends: its bottom, less the "N more" line while that is drawn. */
function sightEnd(list: HTMLElement): number {
  // The line stands at the box's very bottom, over its padding, while it is drawn.
  const more = list.querySelector<HTMLElement>("[data-confirm-more]");
  const under =
    more?.getBoundingClientRect().height ?? (parseFloat(getComputedStyle(list).paddingBottom) || 0);
  return list.getBoundingClientRect().bottom - under;
}

/** Whether a list is laid out: jsdom lays out nothing. */
const laidOut = (list: HTMLElement) => list.getBoundingClientRect().height > 0;

/** How many of `rows` are below the box, or, unlaid, below the first seven. */
function belowOf(list: HTMLElement, rows: readonly HTMLElement[]): number {
  if (!laidOut(list)) return Math.max(0, rows.length - IN_SIGHT);
  const end = sightEnd(list) + 0.5;
  return rows.filter((row) => row.getBoundingClientRect().bottom > end).length;
}

/**
 * **One of the two lists**: its head and count, and its items in a box of seven, the "N more"
 * line last while items are below it.
 */
function Items({ head, items }: { head: string; items: readonly Item[] }) {
  const headId = useId();
  const list = useRef<HTMLDivElement>(null);
  const [below, setBelow] = useState(Math.max(0, items.length - IN_SIGHT));
  // The first item that was below the box as the focus came to the "N more" line.
  const revealed = useRef(IN_SIGHT);
  const measure = () => {
    const element = list.current;
    if (element === null) return;
    setBelow(belowOf(element, itemRows(element)));
  };
  // Scrolled by the pointer or the keys, it says again what is below.
  useLayoutEffect(() => {
    const element = list.current;
    if (element === null) return;
    element.addEventListener("scroll", measure, { passive: true });
    return () => element.removeEventListener("scroll", measure);
  }, []);
  // The box: seven items high, with the line's room under them, heads included, once laid out.
  useLayoutEffect(() => {
    const element = list.current;
    if (element === null || !laidOut(element)) return;
    const rows = itemRows(element);
    if (rows.length <= IN_SIGHT) {
      element.style.removeProperty("max-block-size");
      return;
    }
    const top = element.getBoundingClientRect().top - element.scrollTop;
    const seventh = rows[IN_SIGHT - 1].getBoundingClientRect().bottom - top;
    const line = rows[0].getBoundingClientRect().height;
    const gap = parseFloat(getComputedStyle(element).rowGap) || 0;
    element.style.setProperty("max-block-size", `${seventh + gap + line}px`);
    measure();
    // Once, as it is drawn: its items do not change while it is open.
  }, []);
  const focusOn = (row: HTMLElement | undefined, event: KeyboardEvent) => {
    if (row === undefined) return;
    event.preventDefault();
    event.stopPropagation();
    row.focus();
  };
  // **The keys around the "N more" line**, heard before the list's own: ↓ off the box's last
  // item comes to the line, ↓ and ↑ from the line go on from what it brought into sight, and End
  // goes to the last item, past the line.
  const keys = (event: KeyboardEvent<HTMLDivElement>) => {
    const element = list.current;
    const more = element?.querySelector<HTMLElement>("[data-confirm-more]");
    if (!element || !more || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
      return;
    const at = (event.target as HTMLElement).closest<HTMLElement>('[role="row"]');
    if (at === null || !element.contains(at)) return;
    const rows = itemRows(element);
    if (event.key === "End") {
      focusOn(rows.at(-1), event);
      element.scrollTop = element.scrollHeight;
      return;
    }
    if (event.key === "ArrowDown" && at === more) return focusOn(rows[revealed.current], event);
    if (event.key === "ArrowUp" && at === more) return focusOn(rows[revealed.current - 1], event);
    if (event.key === "ArrowDown") {
      const next = rows[rows.indexOf(at) + 1];
      if (
        next !== undefined &&
        laidOut(element) &&
        next.getBoundingClientRect().bottom > sightEnd(element) + 0.5
      )
        focusOn(more, event);
    }
  };
  // **The focus on the line brings the next items into sight**: the first below the box goes to
  // its top. Where nothing is left below then, the line goes, and the focus is on that item.
  const reveal = (event: FocusEvent<HTMLDivElement>) => {
    const element = list.current;
    if (!element || !(event.target as HTMLElement).matches("[data-confirm-more]")) return;
    const rows = itemRows(element);
    const end = sightEnd(element) + 0.5;
    const first = rows.findIndex((row) => row.getBoundingClientRect().bottom > end);
    if (first < 0) return;
    revealed.current = first;
    if (!laidOut(element)) return;
    const style = getComputedStyle(element);
    element.scrollTop +=
      rows[first].getBoundingClientRect().top -
      element.getBoundingClientRect().top -
      (parseFloat(style.paddingTop) || 0);
    if (belowOf(element, rows) === 0) rows[first].focus();
  };
  const groups = groupsOf(items);
  return (
    <div data-scope="confirm-list" data-part="list" onKeyDownCapture={keys} onFocus={reveal}>
      <h3 id={headId} className="ui-text-label" data-scope="confirm-list" data-part="head">
        {head}{" "}
        <span data-scope="confirm-list" data-part="count">
          {items.length}
        </span>
      </h3>
      <List ref={list} aria-labelledby={headId}>
        {groups.map(([group, members]) =>
          group === undefined ? (
            members.map((one) => <ItemRow key={one.id} item={one} />)
          ) : (
            <ListRowSection
              key={group}
              id={`group:${group}`}
              title={group}
              named
              aria-label={group}
            >
              {members.map((one) => (
                <ItemRow key={one.id} item={one} />
              ))}
            </ListRowSection>
          ),
        )}
        {below > 0 && (
          <ListRow id="more" textValue={moreSaid(below)} data-confirm-more="">
            <RowLabel>{moreSaid(below)}</RowLabel>
          </ListRow>
        )}
      </List>
    </div>
  );
}

/** `items` under their caller's heads, in the order the heads first come; none, one run. */
function groupsOf(items: readonly Item[]): [string | undefined, Item[]][] {
  const groups = new Map<string | undefined, Item[]>();
  for (const one of items) {
    const members = groups.get(one.group) ?? [];
    members.push(one);
    groups.set(one.group, members);
  }
  return [...groups];
}

/** **Words the item's row is described by**, drawn nowhere: the row hears them (`RowHeard`). */
function Heard({ children }: { children: string }) {
  const heard = useContext(RowHeard);
  const id = useId();
  useLayoutEffect(() => heard?.add("description", id), [heard, id]);
  return (
    <span id={id} hidden>
      {children}
    </span>
  );
}

/**
 * **One item**: its name, its repo with its branch's fate or its reason, its mark and size. Drawn
 * again only when it changes: a scroll that changes what is below the box draws its list's line,
 * never its items (W1).
 */
const ItemRow = memo(function ItemRow({ item }: { item: Item }) {
  const now = useNowDate();
  const size = item.going ? sizeWords(item.size, now) : undefined;
  const tip = [size?.tip, item.changed ? CHANGED_SAID : undefined].filter(Boolean).join(" ");
  return (
    <ListRow
      id={item.id}
      textValue={item.name}
      tip={tip === "" ? undefined : tip}
      data-confirm-item=""
    >
      <RowLabel>{item.name}</RowLabel>
      <RowDescription>
        {item.repo} ·{" "}
        {item.going ? (
          <span data-confirm-fate="">
            {item.branch === "deleted" ? BRANCH_DELETED : BRANCH_KEPT}
          </span>
        ) : (
          <span data-confirm-reason="">{item.reason}</span>
        )}
      </RowDescription>
      <RowTrail>
        {item.changed && (
          <span data-confirm-changed="" className="ui-text-meta">
            {CHANGED}
          </span>
        )}
        {size !== undefined && (
          <span data-confirm-size="" className="ui-text-meta">
            {size.name === undefined ? (
              size.shown
            ) : (
              <span role="img" aria-label={size.name}>
                {size.shown}
              </span>
            )}
          </span>
        )}
      </RowTrail>
      {size?.description !== undefined && <Heard>{size.description}</Heard>}
      {item.changed && <Heard>{CHANGED_SAID}</Heard>}
    </ListRow>
  );
});
