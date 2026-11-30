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
  createContext,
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
  type RefObject,
} from "react";
import { computeAccessibleName } from "dom-accessibility-api";
import { useNowDate } from "../../rowClock";
import { Tooltip } from "../tooltip/Tooltip";
import { CutRoom, CutWords, fontOf, useCutRoom } from "../list/CutWords";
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
  /**
   * What goes, in any order: drawn largest first, sizes not known last. Its items are drawn
   * again only when the array is a new one, so a caller keeps it while nothing in it changes.
   */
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
   * caller's next place (its tile's filter), then its list. Required: every caller says where
   * the keyboard lands, so none leaves it on the page (R-391, R-591).
   */
  returnTo: readonly (() => HTMLElement | null)[];
}

/** How many items a list's box shows. */
const IN_SIGHT = 7;

/** Whether `element` has words a reader names it by. */
function named(element: Element): boolean {
  // The accessible name as a reader computes it: the computation the tests' check uses
  // (`toHaveAccessibleName`), so the two never disagree.
  return computeAccessibleName(element).trim() !== "";
}

/** Whether the keyboard is on something named now in `doc`, not the page. */
function onSomethingNamed(doc: Document): boolean {
  const at = doc.activeElement;
  return at !== null && at !== doc.body && named(at);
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
  returnTo,
}: ConfirmListProps) {
  const [waiting, setWaiting] = useState(false);
  // The document it is drawn in, for its close's last step, which runs after it has gone.
  const lists = useRef<HTMLDivElement>(null);
  const doc = useRef<Document | null>(null);
  useLayoutEffect(() => {
    doc.current = lists.current?.ownerDocument ?? null;
  }, []);
  // Made once for the lists it is given, so a press draws no item again.
  const going = useMemo<Item[]>(
    // Under a caller's heads, the heads keep its order and each sorts its own.
    () =>
      // MUTATION (K0, reverted next): the first chosen folder is not listed.
      groupsOf(goes.slice(1)).flatMap(([, members]) =>
        goesInOrder(members).map((one) => ({ ...one, going: true as const })),
      ),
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
    // An act that throws as it starts answers as one that refuses: the button is back. What
    // a refusal says is the caller's to show (U5.2 opens the list again with it).
    Promise.resolve().then(onAct).then(back, back);
  };
  const nothing = goes.length === 0;
  const hint = nothing ? NOTHING_GOES : waiting ? WAITING : undefined;
  return (
    <Dialog
      title={title}
      description={description}
      onClose={onClose}
      // On the first item of its first list, under a head too: the first stop the family finds
      // there is not an item.
      initialFocus={(dialog) =>
        dialog.querySelector<HTMLElement>('[data-scope="confirm-list"] [data-confirm-item]')
      }
      summary={summarySaid({ goes: goes.length, stays: stays.length, bytes, unmeasured })}
      main={{
        children: act,
        onPress: press,
        isDisabled: hint !== undefined,
        tooltip: hint,
      }}
      afterClose={() => {
        // What opened it took the keyboard back, if it could (`Dialog`'s own return).
        const at = doc.current ?? document;
        if (onSomethingNamed(at)) return;
        for (const find of returnTo) {
          const place = find();
          if (place === null || !place.isConnected || !named(place)) continue;
          place.focus();
          // A list hands the keyboard to its row.
          if (place.contains(place.ownerDocument.activeElement)) return;
        }
      }}
    >
      <div ref={lists} data-scope="confirm-list" data-part="lists">
        {/* A list whose items change is drawn anew, its box and its line measured again. */}
        {goes.length > 0 && <Items key={idsOf(going)} head={GOES} items={going} />}
        {stays.length > 0 && <Items key={idsOf(staying)} head={STAYS} items={staying} />}
      </div>
    </Dialog>
  );
}

type Item = (Going & { going: true }) | (Staying & { going: false });

/** A list's items, by their ids in order. */
const idsOf = (items: readonly Item[]) => JSON.stringify(items.map((one) => one.id));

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
  // Unlaid (jsdom), the first item that was below the box as the focus came to the line.
  const revealed = useRef(IN_SIGHT);
  // The line's key in the collection, which no caller's id can be.
  const moreKey = `${useId()}-more`;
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
  // **The box**: seven items high, with the line's room under them, heads included. Sized once
  // its rows are laid out, which is not as it is first drawn: React Aria draws a list's rows a
  // commit after the list, and the dialog lays out as it comes in. So it is sized as its size
  // first changes with them, once; a list whose items change is drawn anew (its key).
  useLayoutEffect(() => {
    const element = list.current;
    if (element === null) return;
    let sized = false;
    const size = () => {
      const rows = itemRows(element);
      if (sized || !laidOut(element) || rows.length === 0) return;
      sized = true;
      if (rows.length > IN_SIGHT) {
        const top = element.getBoundingClientRect().top - element.scrollTop;
        const seventh = rows[IN_SIGHT - 1].getBoundingClientRect().bottom - top;
        const line = rows[0].getBoundingClientRect().height;
        const gap = parseFloat(getComputedStyle(element).rowGap) || 0;
        element.style.setProperty("max-block-size", `${seventh + gap + line}px`);
      }
      measure();
    };
    size();
    if (sized || typeof ResizeObserver === "undefined") return;
    const laid = new ResizeObserver(() => {
      size();
      if (sized) laid.disconnect();
    });
    laid.observe(element);
    return () => laid.disconnect();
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
    if (at === more && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      // From the line, on from the first item in sight now, wherever the box was scrolled to.
      const top = element.getBoundingClientRect().top - 0.5;
      const first = laidOut(element)
        ? rows.findIndex((row) => row.getBoundingClientRect().top >= top)
        : revealed.current;
      const from = first < 0 ? rows.length - 1 : first;
      return focusOn(rows[event.key === "ArrowDown" ? from : from - 1], event);
    }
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
      <CutRoom>
        <RowRoom list={list}>
          <List ref={list} aria-labelledby={headId}>
            {groups.map(([group, members]) =>
              group === undefined ? (
                members.map((one) => <ItemRow key={one.id} item={one} />)
              ) : (
                <ListRowSection key={group} id={`group:${group}`} title={group} named>
                  {members.map((one) => (
                    <ItemRow key={one.id} item={one} />
                  ))}
                </ListRowSection>
              ),
            )}
            {below > 0 && (
              <ListRow id={moreKey} textValue={moreSaid(below)} data-confirm-more="">
                <RowLabel>{moreSaid(below)}</RowLabel>
              </ListRow>
            )}
          </List>
        </RowRoom>
      </CutRoom>
    </div>
  );
}

/** `items` under their caller's heads, in the order the heads first come; none, one run. */
function groupsOf<T extends { group?: string }>(items: readonly T[]): [string | undefined, T[]][] {
  const groups = new Map<string | undefined, T[]>();
  for (const one of items) {
    const members = groups.get(one.group) ?? [];
    members.push(one);
    groups.set(one.group, members);
  }
  return [...groups];
}

/** **What a list's rows take from its room around their parts**, read off its first item. */
interface RowEdges {
  /** The room's width less a row's content box: the list's padding, a scrollbar's gutter and the
   *  row's padding. */
  edge: number;
  /** The row's gap between its name, its description and its trail, and the trail's own. */
  gap: number;
  trailGap: number;
  /** The font a row's description and trail are drawn in, which is not its name's. */
  partFont: string;
}

const RowEdgesOf = createContext<RowEdges | null>(null);

const sameRoom = (one: RowEdges | null, other: RowEdges) =>
  one !== null &&
  one.edge === other.edge &&
  one.gap === other.gap &&
  one.trailGap === other.trailGap &&
  one.partFont === other.partFont;

/**
 * **What a list's rows leave their names**: read once from its first item each time its room is
 * told a width or a font, never by a row (W1), and handed to every item, which takes its own
 * description and trail from it as its room's measure says them (D8.8, C81).
 */
function RowRoom({
  list,
  children,
}: {
  list: RefObject<HTMLDivElement | null>;
  children: ReactNode;
}) {
  const room = useCutRoom();
  const [read, setRead] = useState<RowEdges | null>(null);
  useLayoutEffect(() => {
    const element = list.current;
    if (element === null || room.width <= 0) return;
    const row = element.querySelector<HTMLElement>('[role="row"][data-confirm-item]');
    const part = row?.querySelector<HTMLElement>('[data-part="description"]');
    if (!row || !part) return;
    const style = getComputedStyle(row);
    const content =
      row.clientWidth -
      (parseFloat(style.paddingInlineStart) || 0) -
      (parseFloat(style.paddingInlineEnd) || 0);
    const trail = element.querySelector<HTMLElement>('[data-part="trail"]');
    const next: RowEdges = {
      edge: room.width - content,
      gap: parseFloat(style.columnGap) || 0,
      trailGap: trail === null ? 0 : parseFloat(getComputedStyle(trail).columnGap) || 0,
      partFont: fontOf(part),
    };
    // eslint-disable-next-line react-hooks/set-state-in-effect -- what it reads is its rows' layout, read before the paint
    setRead((was) => (sameRoom(was, next) ? was : next));
  }, [room, list]);
  return <RowEdgesOf.Provider value={read}>{children}</RowEdgesOf.Provider>;
}

/**
 * **What an item's other parts take from its list's room**, for its name's `CutWords`: the row's
 * edge, its description, which never gives way (`dialog.css`), and its trail, each with its gap,
 * measured in the parts' font. Rounded up, so a name never runs past its box by a part's
 * fraction of a pixel. Not `giveWay`'s: nothing in an item gives way but its name. The trail is
 * drawn in every row, empty in a staying one, so its gap is always taken. 0 until its list's
 * rows are read, before the paint (`RowRoom`), when the name is cut to the room's whole width.
 */
function lessOf(
  row: RowEdges | null,
  measure: (text: string, font: string) => number,
  description: string,
  trail: readonly string[],
): number {
  if (row === null) return 0;
  const width = (text: string) => Math.ceil(measure(text, row.partFont));
  const trailWidth =
    trail.reduce((sum, one) => sum + width(one), 0) + row.trailGap * Math.max(0, trail.length - 1);
  return row.edge + 2 * row.gap + width(description) + trailWidth;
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
  // Only a stale size says an age, so only its row reads the clock (W1).
  return item.going && item.size.state === "known" && item.size.stale ? (
    <AgedRow item={item} />
  ) : (
    <ItemRowAt item={item} now={undefined} />
  );
});

/** An item whose size says when it was measured, drawn again as the clock moves. */
function AgedRow({ item }: { item: Item }) {
  return <ItemRowAt item={item} now={useNowDate()} />;
}

/** The epoch, for a size that says no age (`sizeWords` reads the time only for a stale one). */
const NO_AGE = new Date(0);

function ItemRowAt({ item, now }: { item: Item; now: Date | undefined }) {
  const size = item.going ? sizeWords(item.size, now ?? NO_AGE) : undefined;
  const room = useCutRoom();
  const row = useContext(RowEdgesOf);
  // What becomes of its branch, or why it stays: the words after its repo.
  const then = item.going
    ? item.branch === "deleted"
      ? BRANCH_DELETED
      : BRANCH_KEPT
    : item.reason;
  const trail = [item.changed ? CHANGED : undefined, size?.shown].filter(
    (one): one is string => one !== undefined,
  );
  // The row's tooltip is its size's alone; the Changed mark has its own, so each sentence is
  // said whole, never run into the other.
  return (
    <ListRow id={item.id} textValue={item.name} tip={size?.tip} data-confirm-item="">
      <RowLabel>
        <CutWords
          text={item.name}
          less={lessOf(row, room.measure, `${item.repo} · ${then}`, trail)}
        />
      </RowLabel>
      <RowDescription>
        {item.repo} ·{" "}
        <span
          data-confirm-fate={item.going ? "" : undefined}
          data-confirm-reason={item.going ? undefined : ""}
        >
          {then}
        </span>
      </RowDescription>
      <RowTrail>
        {item.changed && (
          // A mark inside a row: its tooltip is the pointer's, and takes no Tab stop (the
          // tooltip family's rule); the keyboard hears it as the row's description.
          <Tooltip tip={CHANGED_SAID}>
            <span data-confirm-changed="" className="ui-text-meta">
              {CHANGED}
            </span>
          </Tooltip>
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
}
