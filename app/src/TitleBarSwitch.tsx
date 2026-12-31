// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  Fragment,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from "react";
import { House, Plus } from "lucide-react";
import { closestCenter, DndContext, PointerSensor, useSensor, useSensors } from "@dnd-kit/core";
import { arrayMove, horizontalListSortingStrategy, SortableContext } from "@dnd-kit/sortable";
import {
  ALONG_THE_STRIP,
  DRAG_AFTER_PX,
  SortableTab,
  stripAccessibility,
  type Sortable,
} from "./sortable";
import { OUTSIDE, OUTSIDE_TITLE } from "./actions";
import { pressed } from "./keys/registry";
import { onAMac } from "./tabKeys";
import { type ReportedWorkspaces } from "./planeReport";
import { moves } from "./workspaceSlide";
import { HeldPopover, PopoverFooter, PopoverRule, type KeyHint } from "./ui/popover/Popover";
import { monogramOf } from "./ui/rail/Rail";
import { useProjectTints } from "./ui/rail/projectColour";
import {
  PinSpace,
  PinToggle,
  SwitcherColumns,
  SwitcherFilter,
  SwitcherIcon,
  SwitcherList,
  SwitcherMark,
  SwitcherRow,
} from "./ui/titlebar/Switcher";
import { AT_STATUS, ChipCard, type ChipNotices } from "./ChipNotices";
import {
  AllWorkspaces,
  ChipSlot,
  mostUrgentOf,
  NoticeDot,
  PinnedStrip,
  ProjectCrumb,
  RootChip,
  TitleBarProject,
  TitleBarSlash,
  WorkspaceChip,
} from "./ui/titlebar/TitleBarWorkspaces";
import {
  pinKeySaid,
  pinOfKey,
  projectsFound,
  sideways,
  stepTarget,
  Swipe,
  workspacesFound,
  workspacesKeyCap,
  workspacesKeySaid,
  type Step,
} from "./workspaceSwitch";

/**
 * **The strip's stop**: the chip of the workspace in front, else the plane root's house while the
 * root is (#3654), else the ⌄. Where the keyboard goes when what it was on has gone: a switcher
 * closed on nothing it came from, or a card whose chip went with it (#3651's review).
 */
function stripStop(strip: HTMLElement | null, house: HTMLElement | null): HTMLElement | null {
  return (
    strip?.querySelector<HTMLElement>('[data-part="workspace"][data-selected]') ??
    (house?.hasAttribute("data-selected") === true ? house : null) ??
    strip?.querySelector<HTMLElement>("[data-titlebar-all]") ??
    null
  );
}

/** No pins, one value for every render. */
const NO_PINS: readonly string[] = [];

/** A project as the title bar's switchers list it. */
export type SwitchProject = {
  plane: string;
  /** What the person calls it. */
  name: string;
  /** How many things wait on the person in it, across its workspaces. */
  waiting: number;
  /** Its workspaces, once its plane is read. */
  workspaces?: ReportedWorkspaces;
  /** Why a new workspace cannot be made in it now (a project opened read-only), if it cannot. */
  cannotCreate?: string;
  /** What isn't saved in it, as its rail icon marks it (#10005, `unsavedMark.ts`), if anything. */
  unsaved?: { words: string; blocked: boolean };
};

/** What the title bar asks the window to do. */
export type SwitchDoes = {
  /** Brings `plane` to the front, on `workspace` (the root's name for the root), sliding the
   *  way `step` went when a step asked for it. */
  go: (plane: string, workspace: string, step?: Step) => void;
  /** Brings `plane` to the front on the workspace it was last on (R81). */
  choose: (plane: string) => void;
  /** Pins `workspace` of `plane`, or lets its pin go. */
  pin: (plane: string, workspace: string, pinned: boolean) => void;
  /** Asks for a new workspace in `plane` (R108). */
  create: (plane: string) => void;
};

/** **What the pinned strip's arrows walk** (#5912): a chip, by its workspace; the dot of the
 *  notices on one, by its workspace; or the ⌄. */
type StripItem = { chip: string } | { dot: string } | typeof ALL;
/** The ⌄, as a {@link StripItem}. */
const ALL = "all";

/** Which of the two switchers is open, if one is. */
type Open = "workspaces" | "projects" | undefined;

/** The keys the two-column switcher answers to (R100): it steps across to the workspaces too. */
const PROJECT_KEYS: readonly KeyHint[] = [
  { keys: ["↑", "↓"], does: "move" },
  { keys: ["→"], does: "workspaces" },
  { keys: ["⏎"], does: "go" },
  { keys: ["esc"], does: "close" },
];

/** A row's mark: the plane root's house, or a project's monogram. */
const rootMark = (
  <SwitcherIcon>
    <House />
  </SwitcherIcon>
);

/** The open switches' ways to close, one per title bar drawn. */
const closers = new Set<() => boolean>();

/**
 * **Closes the title bar's popover, if one is open**: the workspace popover, or the project
 * switcher while the rail hides. A way into Settings closes it in the same press, then shows
 * Settings (#10011, the spike #9994's finding): it is the title bar's own, so it never keeps
 * Settings out. `true` when one was open.
 */
export function closeTheSwitch(): boolean {
  let closed = false;
  for (const close of closers) closed = close() || closed;
  return closed;
}

/**
 * **The project in front and its workspaces, in the title bar** (#2916, spec #2897 R90–R115,
 * N22): after the window controls, and after the rail's show while the rail hides itself, the
 * project's name, a faint slash, and its pinned workspaces as chips (no limit, each with what
 * waits in it, the current one lit), the dashed chip that pins the current workspace while it is
 * not pinned, and the ⌄ that opens every workspace.
 *
 * - **With the rail shown** the name is words (R92); with it hidden the name is a crumb — its
 *   mark, its name and ⌄ — that opens the two-column switcher of every project and workspace
 *   (R93–R100), since the rail that names the projects is out of sight.
 * - **⌥⌘P** (Ctrl+Alt+Shift+P elsewhere, `workspaceSwitch.opensTheWorkspaces`) opens and closes
 *   the workspace popover, or the two-column switcher while the rail is hidden (R106 as the
 *   operator's ruling of 2026-10-24 amends it; ⌘P stays the palette's). **⌘1–⌘9** (Ctrl+1–9
 *   elsewhere) go to the first nine pins (R111). None of them acts while a dialog is up.
 * - **A sideways swipe over the title bar** steps one pin per gesture, round the ends (R112);
 *   over a strip too long to show whole, it scrolls the strip instead (R103). Anywhere else a
 *   sideways scroll scrolls what is under it.
 * - **A step leaves the current chip in sight** (R104): scrolled to, smoothly, or at once under
 *   reduced motion.
 */
export function TitleBarSwitch({
  projects,
  inFront,
  railShown,
  held,
  does,
  menuOf,
  notices,
  dimmed = false,
}: {
  /** The notices hung from the chips of the project in front (#3648): each chip's dot, and the
   *  card that is up. */
  notices?: ChipNotices;
  projects: readonly SwitchProject[];
  inFront: string;
  /** The rail is shown, so the bar names the project in words; hidden, the name switches. */
  railShown: boolean;
  /** The palette is up: the keys are not this bar's (a modal is the key registry's to find). */
  held?: boolean;
  does: SwitchDoes;
  /** A chip's context menu, around the chip: the workspace's rows of the catalogue, or the
   *  plane root's for its chip (`OUTSIDE`). */
  menuOf?: (workspace: string, chip: ReactNode) => ReactNode;
  /** Its chips are dimmed: Settings shows, and they name the work under it (#10012). */
  dimmed?: boolean;
}) {
  const mac = onAMac();
  const front = projects.find((one) => one.plane === inFront);
  const workspaces = front?.workspaces;
  const pins = workspaces?.pins ?? NO_PINS;
  const focused = workspaces?.focused;
  const [open, setOpen] = useState<Open>();
  const openNow = useRef(open);
  useLayoutEffect(() => {
    openNow.current = open;
  });
  useEffect(() => {
    const close = () => {
      if (openNow.current === undefined) return false;
      openNow.current = undefined;
      setOpen(undefined);
      return true;
    };
    closers.add(close);
    return () => {
      closers.delete(close);
    };
  }, []);
  const crumb = useRef<HTMLButtonElement>(null);
  const all = useRef<HTMLButtonElement>(null);
  const strip = useRef<HTMLDivElement>(null);
  const house = useRef<HTMLButtonElement>(null);
  const tintOf = useProjectTints();
  // **A pin's drag** (#3128): by the pointer only, past a few pixels so a press is still a press;
  // the keyboard's way is the chip's menu, Move left and Move right.
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: DRAG_AFTER_PX } }),
  );
  const dragWords = useMemo(() => stripAccessibility("pinned workspace", (id) => String(id)), []);
  // **The chip a card hangs from** (#3648): found in the strip as it is drawn, so a chip drawn
  // again, or scrolled, is still the one the card points at.
  // The status bar's card is the status bar's to draw (#3653).
  const cardOn = notices?.open === AT_STATUS ? undefined : notices?.open;
  /** The chip whose dot was pressed: its card takes the keyboard as it comes (#3648's review). */
  const [handTo, setHandTo] = useState<string>();
  /** **Where the keyboard last landed in the strip** (#5912), and the project and workspace in
   *  front then: the strip's one Tab stop, until another workspace or project comes to the
   *  front. */
  const [roved, setRoved] = useState<{ to: StripItem; plane: string; focused?: string }>();
  const anchor = useMemo(
    () => ({
      get current(): Element | null {
        // The plane root's house stands outside the strip (#3654).
        if (cardOn === OUTSIDE) return house.current;
        return (
          [...(strip.current?.querySelectorAll<HTMLElement>('[data-part="workspace"]') ?? [])].find(
            (one) => one.dataset.chipOf === cardOn,
          ) ?? null
        );
      },
    }),
    [cardOn],
  );
  /** Where the keyboard was when a switcher opened, to give it back as the switcher closes. */
  const openedFrom = useRef<Element | null>(null);
  // **The keyboard back where it was** once a switcher has closed, by Escape or by a switch:
  // where it was, while that is still drawn, else the chip of the workspace in front: the
  // plane root's house while the root is (#3654), which stands outside the strip.
  const wasOpen = useRef(open);
  useEffect(() => {
    const before = wasOpen.current;
    wasOpen.current = open;
    if (before === undefined || open !== undefined) return;
    const from = openedFrom.current;
    openedFrom.current = null;
    queueMicrotask(() => {
      const at = document.activeElement;
      if (at !== null && at !== document.body && at.isConnected) return;
      if (from instanceof HTMLElement && from.isConnected && from.closest("[hidden]") === null) {
        from.focus({ preventScroll: true });
        return;
      }
      const chosen = stripStop(strip.current, house.current);
      chosen?.focus({ preventScroll: true });
    });
  }, [open]);

  // **Hiding the rail closes the switcher** (R84), and showing it closes the other.
  const [railWas, setRailWas] = useState(railShown);
  if (railWas !== railShown) {
    setRailWas(railShown);
    setOpen(undefined);
  }

  const goTo = (workspace: string, step?: Step) => {
    setOpen(undefined);
    // Choosing the current chip does nothing (R113).
    if (workspace === focused) return;
    does.go(inFront, workspace, step);
  };

  // The keys, claimed wherever the keyboard is, before a terminal hears them; never behind
  // something modal (the palette, a dialog), whose keys they are then.
  const read = workspaces !== undefined;
  const latest = useRef({ goTo, pins, held, railShown, mac, read, open });
  useLayoutEffect(() => {
    latest.current = { goTo, pins, held, railShown, mac, read, open };
  });
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const now = latest.current;
      // The keys and their context rules are the registry's (#2921): a modal that is up and the
      // palette keep them; off a Mac a pin's Ctrl chord is a chat's while it has the keyboard; the
      // popover's key is taken from a chat on purpose.
      const hit = pressed(e, ["workspaces.open", "workspace.pin"], {
        mac: now.mac,
        palette: now.held === true,
      });
      if (hit === undefined) return;
      if (hit.id === "workspaces.open") {
        e.preventDefault();
        e.stopPropagation();
        if (e.repeat) return;
        // The workspace popover stands under the ⌄, which is drawn once the plane is read.
        if (now.railShown && !now.read) return;
        if (now.open !== undefined) {
          setOpen(undefined);
          return;
        }
        openedFrom.current = document.activeElement;
        setOpen(now.railShown ? "workspaces" : "projects");
        return;
      }
      const place = pinOfKey(e, now.mac);
      if (place === undefined) return;
      const to = now.pins[place - 1];
      if (to === undefined) return;
      e.preventDefault();
      e.stopPropagation();
      now.goTo(to);
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, []);

  const focusedNow = useRef(focused);
  useLayoutEffect(() => {
    focusedNow.current = focused;
  });
  // **The swipe** (R112): one step per gesture, over the title bar only.
  useEffect(() => {
    const swipe = new Swipe();
    const wheel = (e: WheelEvent) => {
      const on = e.target;
      if (!(on instanceof Element) || on.closest('[data-testid="title-bar"]') === null) return;
      const dx = sideways(e);
      if (dx === undefined) return;
      // A strip too long to show whole scrolls itself instead (R103).
      const long = strip.current;
      if (long !== null && long.contains(on) && long.scrollWidth > long.clientWidth + 2) return;
      e.preventDefault();
      const step = swipe.feed(dx, e.timeStamp || performance.now());
      if (step === undefined) return;
      const now = latest.current;
      const to = stepTarget(now.pins, focusedNow.current, step);
      if (to !== undefined) now.goTo(to, step);
    };
    document.addEventListener("wheel", wheel, { passive: false });
    return () => document.removeEventListener("wheel", wheel);
  }, []);

  // **The current chip stays in sight after a step** (R104): smoothly, or at once where nothing
  // moves. Not as the bar is first drawn, where nothing has stepped.
  const steppedFrom = useRef(focused);
  useEffect(() => {
    const from = steppedFrom.current;
    steppedFrom.current = focused;
    if (from === undefined || from === focused) return;
    const chip = strip.current?.querySelector<HTMLElement>(
      '[data-part="workspace"][data-selected]',
    );
    if (chip === null || chip === undefined || typeof chip.scrollIntoView !== "function") return;
    chip.scrollIntoView({
      inline: "nearest",
      block: "nearest",
      behavior: moves() ? "smooth" : "auto",
    });
  }, [focused]);

  if (front === undefined) return null;
  /** Opens or closes `which` from its own opener, minding where the keyboard was. */
  const toggle = (which: Exclude<Open, undefined>) => {
    const closing = open === which;
    if (!closing) openedFrom.current = document.activeElement;
    setOpen(closing ? undefined : which);
  };
  /** A chip with the workspace's own menu around it, where the window gives one. */
  const withMenu = (workspace: string, drawn: ReactNode) =>
    menuOf === undefined ? drawn : menuOf(workspace, drawn);
  // A workspace in front that has gone is drawn dormant, never dashed (#3651's review).
  const unpinned =
    focused !== undefined &&
    focused !== OUTSIDE &&
    !pins.includes(focused) &&
    !(workspaces?.dormant ?? NO_PINS).includes(focused)
      ? focused
      : undefined;
  /** The chip that is the strip's stop until the keyboard moves it: the workspace in front's,
   *  else the first pin, else none, and the ⌄ is (charter-app#189). */
  const stop = unpinned ?? (focused !== undefined && pins.includes(focused) ? focused : pins[0]);
  /** How many chats are working in `workspace` (#3127): its chip's mark and description. */
  const workingIn = (workspace: string) => workspaces?.working?.[workspace] ?? 0;
  /** What a chip's dot and description say of the notices hung from it (#3648). */
  const noticesOn = (workspace: string) => {
    const on = notices?.on.get(workspace) ?? [];
    // A chat asking to remove it needs the person: ✋, the most urgent kind (#3652).
    const asking = notices?.needs?.get(workspace) !== undefined;
    if (on.length === 0 && !asking) return undefined;
    return {
      count: on.length,
      kind: mostUrgentOf([...on.map((one) => one.kind), ...(asking ? (["needs"] as const) : [])]),
      // Something on it not seen yet: its "new" pip (#6004).
      fresh: notices?.fresh?.has(workspace) === true,
    };
  };
  /** Shows `workspace`'s card, the keyboard going into it as it comes: a dot's press, or a
   *  dormant chip's (#3651), either of which goes or stays behind the card (WCAG 2.4.3). */
  const showCard = (workspace: string) => {
    if (notices === undefined) return;
    setHandTo(workspace);
    notices.show(workspace);
  };
  /** Whether `workspace`'s chip wears the dot of its notices: while their card is not up, and a
   *  ✋ until its chat is answered, whatever card is up (#3652). */
  const dotShown = (workspace: string) =>
    noticesOn(workspace) !== undefined &&
    notices !== undefined &&
    (notices.needs?.get(workspace) !== undefined || notices.open !== workspace);
  /** Where the keyboard last landed in the strip, while it is still drawn and nothing else has
   *  come to the front since (#5912). */
  const rovedTo =
    roved !== undefined &&
    roved.plane === inFront &&
    roved.focused === focused &&
    (roved.to === ALL ||
      ("chip" in roved.to
        ? pins.includes(roved.to.chip) ||
          (workspaces?.dormant ?? NO_PINS).includes(roved.to.chip) ||
          roved.to.chip === unpinned
        : dotShown(roved.to.dot)))
      ? roved.to
      : undefined;
  /** **Whether `item` is the strip's one Tab stop** (charter-app#189, #5912): where the keyboard
   *  last landed in it, else the chip of the workspace in front, else the first pin, else the ⌄. */
  const isStop = (item: StripItem) => {
    const at = rovedTo ?? (stop === undefined ? ALL : { chip: stop });
    if (at === ALL || item === ALL) return at === item;
    return "chip" in at
      ? "chip" in item && at.chip === item.chip
      : "dot" in item && at.dot === item.dot;
  };
  /** The keyboard landed on `item` in the strip: it is the stop now (#5912). */
  const rove = (item: HTMLElement) => {
    const to: StripItem | undefined =
      item.dataset.chipOf !== undefined
        ? { chip: item.dataset.chipOf }
        : item.hasAttribute("data-titlebar-all")
          ? ALL
          : item.dataset.dotOf !== undefined
            ? { dot: item.dataset.dotOf }
            : undefined;
    if (to !== undefined) setRoved({ to, plane: inFront, focused });
  };
  /** A chip in its slot, with the dot of its notices while their card is not up (#3648). A
   *  dormant chip has no menu: its workspace's rows are of a workspace the project lacks. */
  const slotted = (workspace: string, drawn: ReactNode, menued = true, dragged?: Sortable) => {
    const shows = noticesOn(workspace);
    const asker = notices?.needs?.get(workspace);
    return (
      <ChipSlot
        working={workingIn(workspace) > 0}
        fresh={shows?.fresh === true}
        // A pin is carried by its slot, so its dot and its mark go with it, by a translation only:
        // no chip changes size, and a neighbour moves only to make the drop place (#3128).
        ref={dragged?.sortable.setNodeRef}
        style={dragged?.style}
        data-dragging={dragged?.sortable.isDragging === true ? "" : undefined}
        data-dimmed={dimmed ? "" : undefined}
      >
        {shows !== undefined && notices !== undefined && dotShown(workspace) && (
          <NoticeDot
            workspace={workspace === OUTSIDE ? OUTSIDE_TITLE : workspace}
            count={shows.count}
            kind={shows.kind}
            fresh={shows.fresh}
            // The house is no strip's: its dot is a Tab stop of its own. In the strip, a dot is
            // the stop once the arrows land on it (#5912).
            stop={workspace === OUTSIDE || isStop({ dot: workspace })}
            onPress={() => {
              if (asker !== undefined) {
                // ✋: the asking chat comes forward and takes the keyboard, since the consent is
                // answered on its band (#3652). The workspace's own notices, if it has any, come
                // up on their card beside it, which takes no keyboard.
                if ((notices.on.get(workspace)?.length ?? 0) > 0) notices.show(workspace);
                notices.bring?.(asker);
                return;
              }
              // A press is the person asking for it: the keyboard goes to the card, since the
              // dot it was on goes as the card comes (WCAG 2.4.3).
              showCard(workspace);
            }}
          />
        )}
        {menued ? withMenu(workspace, drawn) : drawn}
      </ChipSlot>
    );
  };
  const chip = (workspace: string, at: number) => (
    <SortableTab key={workspace} id={workspace}>
      {(dragged) => pinChip(workspace, at, dragged)}
    </SortableTab>
  );
  /** A pin's chip in its slot, which a drag carries (#3128). */
  const pinChip = (workspace: string, at: number, dragged: Sortable) => {
    const drawn = (
      <WorkspaceChip
        {...dragged.sortable.listeners}
        name={workspace}
        current={workspace === focused}
        tabIndex={isStop({ chip: workspace }) ? 0 : -1}
        waiting={workspaces?.waiting[workspace] ?? 0}
        working={workingIn(workspace)}
        notices={noticesOn(workspace)}
        tooltip={at < 9 ? `${workspace} · ${pinKeySaid(at + 1, mac)}` : workspace}
        onClick={() => goTo(workspace)}
        data-chip-of={workspace}
      />
    );
    return slotted(workspace, drawn, true, dragged);
  };
  /** **A pin whose workspace is gone** (V91c as amended, #3651): drawn dormant after the live
   *  pins, never a way into a workspace the project lacks. Its press shows its notice. */
  const dormant = (workspaces?.dormant ?? NO_PINS).filter((name) => !pins.includes(name));
  const dormantChip = (workspace: string) => (
    <Fragment key={`${workspace}~`}>
      {slotted(
        workspace,
        <WorkspaceChip
          name={workspace}
          variant="dormant"
          tabIndex={isStop({ chip: workspace }) ? 0 : -1}
          notices={noticesOn(workspace)}
          tooltip={`${workspace} is gone, kept dormant`}
          onClick={() => showCard(workspace)}
          data-chip-of={workspace}
        />,
        false,
      )}
    </Fragment>
  );
  const card = cardOn === undefined ? undefined : notices?.on.get(cardOn);

  return (
    <>
      {railShown ? (
        <TitleBarProject name={front.name} />
      ) : (
        <ProjectCrumb
          name={front.name}
          mark={<SwitcherMark letters={monogramOf(front.name)} colour={tintOf(front.name)} small />}
          ref={crumb}
          open={open === "projects"}
          onPress={() => toggle("projects")}
        />
      )}
      <TitleBarSlash />
      {/* The plane root's chip (#3654): always here, outside the strip so it never scrolls
          away, and with no pin to let go. Its menu is the root's, which has none either. */}
      <Fragment key="root">
        {slotted(
          OUTSIDE,
          <RootChip
            ref={house}
            name={OUTSIDE_TITLE}
            current={focused === OUTSIDE}
            notices={noticesOn(OUTSIDE)}
            working={workingIn(OUTSIDE)}
            onPress={() => goTo(OUTSIDE)}
          />,
        )}
      </Fragment>
      {/* Drawn once its plane is read: which workspaces it has is the plane's answer. */}
      {workspaces !== undefined && (
        <PinnedStrip name="Pinned workspaces" ref={strip} onRove={rove}>
          <DndContext
            sensors={sensors}
            collisionDetection={closestCenter}
            modifiers={ALONG_THE_STRIP}
            accessibility={dragWords}
            onDragEnd={({ active, over }) => {
              if (over === null || active.id === over.id) return;
              const from = pins.indexOf(String(active.id));
              const to = pins.indexOf(String(over.id));
              if (from < 0 || to < 0) return;
              workspaces.arrange?.(arrayMove([...pins], from, to));
            }}
          >
            <SortableContext items={[...pins]} strategy={horizontalListSortingStrategy}>
              {pins.map(chip)}
            </SortableContext>
          </DndContext>
          {dormant.map(dormantChip)}
          {unpinned !== undefined && (
            <Fragment key={`${unpinned}+`}>
              {slotted(
                unpinned,
                <WorkspaceChip
                  name={unpinned}
                  variant="unpinned"
                  current
                  tabIndex={isStop({ chip: unpinned }) ? 0 : -1}
                  waiting={workspaces?.waiting[unpinned] ?? 0}
                  working={workingIn(unpinned)}
                  notices={noticesOn(unpinned)}
                  tooltip={`Pin ${unpinned}`}
                  onClick={() => does.pin(inFront, unpinned, true)}
                  data-chip-of={unpinned}
                />,
              )}
            </Fragment>
          )}
          <AllWorkspaces
            ref={all}
            keys={workspacesKeySaid(mac)}
            open={open === "workspaces"}
            stop={isStop(ALL)}
            onPress={() => toggle("workspaces")}
          />
        </PinnedStrip>
      )}
      {/* The card of the notices hung from a chip (#3648), over the window: it pushes nothing. */}
      {workspaces !== undefined &&
        cardOn !== undefined &&
        card !== undefined &&
        notices !== undefined && (
          <ChipCard
            workspace={cardOn}
            named={cardOn === OUTSIDE ? OUTSIDE_TITLE : cardOn}
            notices={card}
            anchor={anchor}
            does={notices}
            takesKeyboard={handTo === cardOn}
            // The house is in no strip, so nothing clips it.
            clip={cardOn === OUTSIDE ? undefined : strip}
            onKeyboardTaken={() => setHandTo(undefined)}
            fallback={() => stripStop(strip.current, house.current)}
          />
        )}
      {open === "workspaces" && (
        <HeldPopover
          triggerRef={all}
          isOpen
          onOpenChange={(next) => !next && setOpen(undefined)}
          aria-label="Switch workspace"
          layout="list"
          offset={6}
          data-switcher="workspaces"
        >
          <WorkspacePopover
            project={front}
            keys={workspacesKeyCap(mac)}
            onGo={(workspace) => goTo(workspace)}
            onPin={(workspace, pinned) => does.pin(inFront, workspace, pinned)}
            onCreate={() => {
              setOpen(undefined);
              does.create(inFront);
            }}
            onClose={() => setOpen(undefined)}
          />
        </HeldPopover>
      )}
      {open === "projects" && (
        <HeldPopover
          triggerRef={railShown ? all : crumb}
          isOpen
          onOpenChange={(next) => !next && setOpen(undefined)}
          aria-label="Switch project and workspace"
          layout="list"
          offset={6}
          data-switcher="projects"
        >
          <ProjectSwitcher
            projects={projects}
            inFront={inFront}
            keys={workspacesKeyCap(mac)}
            onGo={(plane, workspace) => {
              setOpen(undefined);
              if (plane === inFront) goTo(workspace);
              else does.go(plane, workspace);
            }}
            onChoose={(plane) => {
              setOpen(undefined);
              if (plane !== inFront) does.choose(plane);
            }}
            onPin={does.pin}
            onClose={() => setOpen(undefined)}
          />
        </HeldPopover>
      )}
    </>
  );
}

/** What a list's keys do: ↑ and ↓ move the chosen row, stopping at the ends (R109). */
function moved(at: number, count: number, key: string): number | undefined {
  if (count === 0) return undefined;
  if (key === "ArrowDown") return Math.min(count - 1, at + 1);
  if (key === "ArrowUp") return Math.max(0, at - 1);
  return undefined;
}

/**
 * **The workspace popover** (R107–R109): 320px, its filter "Go to a workspace in ‹project›…",
 * a row per workspace with its count and its pin, the plane root first, then "+ New
 * workspace…", and the keys in its footer. Typing chooses the first row it finds; ↑ and ↓ stop at
 * the ends; Enter goes; Esc and a press outside close it; a pin's toggle keeps it open.
 */
function WorkspacePopover({
  project,
  keys,
  onGo,
  onPin,
  onCreate,
  onClose,
}: {
  project: SwitchProject;
  keys: string;
  onGo: (workspace: string) => void;
  onPin: (workspace: string, pinned: boolean) => void;
  onCreate: () => void;
  onClose: () => void;
}) {
  const id = useId();
  const [typed, setTyped] = useState("");
  const listed = project.workspaces;
  const names = useMemo(() => {
    const q = typed.trim().toLowerCase();
    const named = (listed?.names ?? []).filter((name) => name.toLowerCase().includes(q));
    const root = q === "" || OUTSIDE_TITLE.toLowerCase().includes(q) ? [OUTSIDE] : [];
    return [...root, ...named];
  }, [listed, typed]);
  const rows = [...names, NEW];
  const [at, setAt] = useState(() => Math.max(0, names.indexOf(listed?.focused ?? "")));
  const chosen = Math.min(at, rows.length - 1);
  const rowId = (place: number) => `${id}-${place}`;
  const go = (row: string) => (row === NEW ? onCreate() : onGo(row));
  const key = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const row = rows[chosen];
      if (row !== undefined && !(row === NEW && project.cannotCreate !== undefined)) go(row);
      return;
    }
    const next = moved(chosen, rows.length, event.key);
    if (next === undefined) return;
    event.preventDefault();
    setAt(next);
  };
  return (
    <>
      <SwitcherFilter
        label={`Go to a workspace in ${project.name}…`}
        value={typed}
        onChange={(value) => {
          setTyped(value);
          // Typing chooses the first row it finds (R109).
          setAt(0);
        }}
        listbox={id}
        active={rows[chosen] === undefined ? undefined : rowId(chosen)}
        keys={keys}
        onKeyDown={key}
      />
      <SwitcherList
        id={id}
        label={`Workspaces in ${project.name}`}
        empty="No workspace matches."
        nothing={names.length === 0}
        count={rows.length}
        aimed={chosen}
        pin={(place) => {
          const row = rows[place];
          return row === OUTSIDE || row === NEW ? (
            <PinSpace />
          ) : (
            <PinToggle
              name={row}
              pinned={listed?.pins.includes(row) ?? false}
              onChange={(pinned) => onPin(row, pinned)}
            />
          );
        }}
        row={(place) => {
          const row = rows[place];
          return row === NEW ? (
            <SwitcherRow
              id={rowId(place)}
              name="New workspace…"
              unavailable={project.cannotCreate}
              mark={
                <SwitcherIcon>
                  <Plus />
                </SwitcherIcon>
              }
              active={place === chosen}
              onPress={onCreate}
            />
          ) : (
            <SwitcherRow
              id={rowId(place)}
              name={row === OUTSIDE ? OUTSIDE_TITLE : row}
              mark={row === OUTSIDE ? rootMark : undefined}
              waiting={listed?.waiting[row] ?? 0}
              active={place === chosen}
              onPress={() => onGo(row)}
            />
          );
        }}
      />
      <PopoverRule />
      <PopoverFooter />
    </>
  );
}

/** The last row of the workspace popover, which makes one (R108). */
const NEW = "\u0000new";

/**
 * **The two-column switcher** (R94–R100), while the rail is hidden: 560px, its filter "Go to a
 * project or workspace…", the projects on the left with their marks and counts, and the
 * workspaces of the one chosen on the right with their counts and pins.
 *
 * A press on a project only shows its workspaces (R97). The arrows move in the column the
 * keyboard is in, which starts in the projects; → steps across to the workspaces and ← back
 * (audit §7.8: the hint is given its behaviour). Enter on a workspace goes there; on a project,
 * to the workspace it was last on (R81). Typing chooses the first project it finds (R98).
 */
function ProjectSwitcher({
  projects,
  inFront,
  keys,
  onGo,
  onChoose,
  onPin,
  onClose,
}: {
  projects: readonly SwitchProject[];
  inFront: string;
  keys: string;
  onGo: (plane: string, workspace: string) => void;
  onChoose: (plane: string) => void;
  onPin: (plane: string, workspace: string, pinned: boolean) => void;
  onClose: () => void;
}) {
  const id = useId();
  const tintOf = useProjectTints();
  const [typed, setTyped] = useState("");
  const listed = useMemo(
    () => projects.map((one) => ({ name: one.name, workspaces: one.workspaces?.names ?? [] })),
    [projects],
  );
  const found = projectsFound(listed, typed);
  const [chosenPlane, setChosenPlane] = useState(inFront);
  const at = found.findIndex((index) => projects[index].plane === chosenPlane);
  const projectAt = at < 0 ? 0 : at;
  const project = found.length > 0 ? projects[found[projectAt]] : undefined;
  const wsNames = project === undefined ? [] : workspacesFound(listed[found[projectAt]], typed);
  const wsRows =
    project === undefined
      ? []
      : typed.trim() === "" || OUTSIDE_TITLE.toLowerCase().includes(typed.trim().toLowerCase())
        ? [OUTSIDE, ...wsNames]
        : wsNames;
  const [column, setColumn] = useState<"projects" | "workspaces">("projects");
  const [wsAt, setWsAt] = useState(() =>
    Math.max(0, wsRows.indexOf(project?.workspaces?.focused ?? "")),
  );
  const wsChosen = Math.min(wsAt, Math.max(0, wsRows.length - 1));
  const projectRowId = (index: number) => `${id}-p-${index}`;
  const wsRowId = (index: number) => `${id}-w-${index}`;
  const show = (plane: string) => {
    setChosenPlane(plane);
    const next = projects.find((one) => one.plane === plane);
    setWsAt(
      Math.max(
        0,
        [OUTSIDE, ...(next?.workspaces?.names ?? [])].indexOf(next?.workspaces?.focused ?? ""),
      ),
    );
  };
  const key = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    const input = event.currentTarget;
    const atEnd = input.selectionStart === input.value.length;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      if (project === undefined) return;
      if (column === "workspaces" && wsRows[wsChosen] !== undefined)
        onGo(project.plane, wsRows[wsChosen]);
      else onChoose(project.plane);
      return;
    }
    if (event.key === "ArrowRight" && atEnd && column === "projects" && wsRows.length > 0) {
      event.preventDefault();
      setColumn("workspaces");
      return;
    }
    if (event.key === "ArrowLeft" && atEnd && column === "workspaces") {
      event.preventDefault();
      setColumn("projects");
      return;
    }
    if (column === "projects") {
      const next = moved(projectAt, found.length, event.key);
      if (next === undefined) return;
      event.preventDefault();
      show(projects[found[next]].plane);
    } else {
      const next = moved(wsChosen, wsRows.length, event.key);
      if (next === undefined) return;
      event.preventDefault();
      setWsAt(next);
    }
  };
  const active =
    column === "projects"
      ? project === undefined
        ? undefined
        : projectRowId(projectAt)
      : wsRows.length === 0
        ? undefined
        : wsRowId(wsChosen);
  return (
    <>
      <SwitcherFilter
        label="Go to a project or workspace…"
        value={typed}
        onChange={(value) => {
          setTyped(value);
          // Typing chooses the first project it finds (R98), and its first workspace.
          const first = projectsFound(listed, value)[0];
          if (first !== undefined) setChosenPlane(projects[first].plane);
          setWsAt(0);
        }}
        listbox={column === "projects" ? `${id}-p` : `${id}-w`}
        active={active}
        keys={keys}
        onKeyDown={key}
      />
      <SwitcherColumns>
        <SwitcherList
          id={`${id}-p`}
          label="Projects"
          header="Projects"
          empty="No project matches."
          count={found.length}
          aimed={projectAt}
          row={(place) => {
            const one = projects[found[place]];
            return (
              <SwitcherRow
                id={projectRowId(place)}
                name={one.name}
                waiting={one.waiting}
                unsaved={one.unsaved}
                mark={<SwitcherMark letters={monogramOf(one.name)} colour={tintOf(one.name)} />}
                active={place === projectAt}
                // A press only shows its workspaces (R97).
                onPress={() => show(one.plane)}
              />
            );
          }}
        />
        <SwitcherList
          id={`${id}-w`}
          label={project === undefined ? "Workspaces" : `Workspaces in ${project.name}`}
          header={project === undefined ? "Workspaces" : `Workspaces in ${project.name}`}
          empty="No workspace matches."
          count={project === undefined ? 0 : wsRows.length}
          aimed={column === "workspaces" ? wsChosen : undefined}
          pin={
            project === undefined
              ? undefined
              : (place) => {
                  const row = wsRows[place];
                  return row === OUTSIDE ? (
                    <PinSpace />
                  ) : (
                    <PinToggle
                      name={row}
                      pinned={project.workspaces?.pins.includes(row) ?? false}
                      onChange={(pinned) => onPin(project.plane, row, pinned)}
                    />
                  );
                }
          }
          row={(place) => {
            const row = wsRows[place];
            return (
              <SwitcherRow
                id={wsRowId(place)}
                name={row === OUTSIDE ? OUTSIDE_TITLE : row}
                mark={row === OUTSIDE ? rootMark : undefined}
                waiting={project?.workspaces?.waiting[row] ?? 0}
                // The workspace Enter would go to, while the keyboard is in this column, or
                // the one the project is on while it is in the other.
                active={place === wsChosen && column === "workspaces"}
                onPress={() => project !== undefined && onGo(project.plane, row)}
              />
            );
          }}
        />
      </SwitcherColumns>
      <PopoverRule />
      <PopoverFooter hints={PROJECT_KEYS} />
    </>
  );
}
