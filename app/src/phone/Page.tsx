// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **One screen of the phone layout** (#9763, #10099): its navigation bar, its heading and what it
 * holds, as the phone design's "Navigation" draws it.
 *
 * - **A tab's first screen** (`large`) has a large title at the top of what scrolls; as the list
 *   scrolls the large title goes and the bar shows the small one. Its heading is the large title.
 * - **A pushed screen** has Back at the bar's start, named for where it goes ("‹ Inbox"), or
 *   "‹ Back" when that name is longer than 12 characters, as iOS does, so the title has room. What
 *   it says is never cut: a long title gives way to it (`phone.css`).
 *   Its small title is its heading. **Swiping from the left edge goes back** too, and only a
 *   finger does: Back is the same act for the keyboard, a pointer and a screen reader.
 * - **The heading takes the keyboard** as the screen opens, so a reader starts at its top. Back
 *   is drawn at phone width, and on a screen opened from another one at every width
 *   (`phone.css`).
 * - **A second line in the bar** (`under`) says a chat's state and where it is, and **a foot**
 *   (`foot`) stands under what scrolls, in reach of a thumb: a chat's composer. A screen whose
 *   own part scrolls (`fills`), a chat's chosen tab, takes the room between them.
 * - **The bar's end** holds what the screen offers there (the computer button on a tab's first
 *   screen). Every target in the bar is the button family's `touch` size.
 */
import {
  useEffect,
  useId,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { ChevronLeft } from "lucide-react";
import { Button } from "../ui/button/Button";
import { GettingStuck, leftUnfinished, WAY_OUT, type UsageDataScreen } from "../ui/gettingStuck";

export interface Back {
  /** Where it goes: "Inbox", or a chat's name. */
  to: string;
  go: () => void;
  /** It goes to the tab's first screen, which stands beside this one where there is room. */
  toTab?: boolean;
}

/** **The longest name Back says**: past it Back says "Back", so the title has room. */
export const BACK_MOST = 12;

/** What Back says: where it goes, or "Back" when that is too long to leave the title room. */
export const backSaid = (to: string) => (to.length > BACK_MOST ? "Back" : to);

/** **How far the large title scrolls before the bar shows the small one**, in px. */
const LARGE_GONE = 40;

/** **How far from the left edge a swipe back starts**, in px, as iOS's edge is. */
const EDGE = 24;

/** **How far a finger moves before the screen decides** whether it is a swipe or a scroll, in
 *  px. */
const SLOP = 8;

/** **How far a finger carries the screen before letting go goes back**: a third of its width. */
const BACK_POINT = 1 / 3;

/**
 * **Swipe back from the left edge** (#10099): a finger that starts at the edge carries the
 * screen with it, and letting go past a third of its width goes back. A slide more down than
 * across is the page's scroll, and a mouse or a pen never swipes: Back is their way. **A swipe
 * that starts on a row or a button does not press it** (#10128).
 */
function useEdgeSwipe(back: Back | undefined, onSwiped: () => void) {
  const [moved, setMoved] = useState<number>();
  const from = useRef<{ x: number; y: number; id: number; across?: boolean; dx: number }>(
    undefined,
  );
  const down = (event: ReactPointerEvent<HTMLElement>) => {
    if (back === undefined || event.pointerType !== "touch") return;
    const left = event.currentTarget.getBoundingClientRect().left;
    if (event.clientX - left > EDGE) return;
    from.current = { x: event.clientX, y: event.clientY, id: event.pointerId, dx: 0 };
  };
  const move = (event: ReactPointerEvent<HTMLElement>) => {
    const start = from.current;
    if (start === undefined || start.id !== event.pointerId) return;
    const dx = event.clientX - start.x;
    const dy = event.clientY - start.y;
    if (start.across === undefined) {
      if (Math.abs(dx) < SLOP && Math.abs(dy) < SLOP) return;
      start.across = Math.abs(dx) > Math.abs(dy);
      if (!start.across) {
        from.current = undefined;
        return;
      }
      // What the finger came down on lets go of its press, as it does when the browser takes a
      // finger for a scroll: React Aria listens for that on the document, so the swipe itself
      // is not ended by it.
      event.currentTarget.ownerDocument.dispatchEvent(
        new PointerEvent("pointercancel", { pointerId: event.pointerId, pointerType: "touch" }),
      );
      // Kept while the finger is down, so the screen follows it past the edge. A pointer the
      // browser has already let go of has nothing to keep, and the swipe goes on without it.
      if (!event.currentTarget.hasPointerCapture(event.pointerId))
        try {
          event.currentTarget.setPointerCapture(event.pointerId);
        } catch {
          // No such pointer any more: its lift still ends the swipe.
        }
    }
    start.dx = Math.max(0, dx);
    setMoved(start.dx);
  };
  const up = (event: ReactPointerEvent<HTMLElement>) => {
    const start = from.current;
    if (start === undefined || start.id !== event.pointerId) return;
    from.current = undefined;
    const width = event.currentTarget.clientWidth;
    const gone = event.type === "pointerup" && start.dx > width * BACK_POINT;
    setMoved(undefined);
    if (gone) {
      onSwiped();
      back?.go();
    }
  };
  return {
    moved,
    handlers:
      back === undefined
        ? {}
        : {
            // On the way down: a pressed row or button lets no one above it hear the finger.
            onPointerDownCapture: down,
            onPointerMove: move,
            onPointerUp: up,
            onPointerCancel: up,
          },
  };
}

export function PhonePage({
  title,
  under,
  back,
  large = false,
  fills = false,
  end,
  foot,
  heading: headingRef,
  screen,
  done,
  children,
}: {
  title: string;
  /** What the bar says under the title, on a pushed screen. */
  under?: ReactNode;
  /** Where Back goes; a tab's first screen has none. */
  back?: Back;
  /** A tab's first screen: the large title, which gives way to the small one on scroll. */
  large?: boolean;
  /** What it holds fills the room under the bar and scrolls by itself. */
  fills?: boolean;
  /** What stands at the bar's end: the computer button. */
  end?: ReactNode;
  /** What stands under what scrolls: a chat's composer. */
  foot?: ReactNode;
  /** Its heading, for an owner that puts the keyboard there again (a tab's first screen). */
  heading?: (element: HTMLHeadingElement | null) => void;
  /** Which of Usage data's screens it is, so where a person gets stuck on it is seen
   *  (`ui/gettingStuck.ts`). None for any other. */
  screen?: UsageDataScreen;
  /** What it is for is done or under way, so leaving it leaves nothing unfinished. */
  done?: boolean;
  children: ReactNode;
}) {
  const id = useId();
  const heading = useRef<HTMLHeadingElement | null>(null);
  const [scrolled, setScrolled] = useState(!large);
  // A pushed screen opens with the keyboard on its heading; a tab's first one is given it by its
  // owner, which knows whether it was opened or came back to.
  useEffect(() => {
    if (!large) heading.current?.focus({ preventScroll: true });
  }, [large]);
  const root = useRef<HTMLElement>(null);
  const { moved, handlers } = useEdgeSwipe(back, () => leftUnfinished(screen, done));
  const Heading = large ? "h1" : "h2";
  const headingElement = (
    <Heading
      id={id}
      ref={(element: HTMLHeadingElement | null) => {
        heading.current = element;
        headingRef?.(element);
      }}
      tabIndex={-1}
      className={large ? "phone-large-title ui-text-large-title" : "phone-title ui-text-heading"}
    >
      {title}
    </Heading>
  );
  return (
    <section
      ref={root}
      className="phone-page"
      aria-labelledby={id}
      data-moved={moved === undefined ? undefined : ""}
      style={moved === undefined ? undefined : { transform: `translateX(${moved}px)` }}
      {...handlers}
    >
      <GettingStuck screen={screen} root={root} done={done} />
      <header className="phone-head" data-scrolled={scrolled || undefined}>
        <div className="phone-head-start">
          {back !== undefined && (
            <Button
              size="touch"
              variant="ghost"
              className={back.toTab === true ? "phone-back to-tab" : "phone-back"}
              icon={<ChevronLeft aria-hidden size={24} strokeWidth={2.25} />}
              aria-label={`Back to ${back.to}`}
              {...WAY_OUT}
              onPress={back.go}
            >
              {backSaid(back.to)}
            </Button>
          )}
        </div>
        {large ? (
          <p className="phone-title ui-text-heading" aria-hidden="true">
            {title}
          </p>
        ) : under === undefined ? (
          headingElement
        ) : (
          <div className="phone-titles">
            {headingElement}
            <p className="phone-under ui-text-meta">{under}</p>
          </div>
        )}
        <div className="phone-head-end">{end}</div>
      </header>
      {fills ? (
        <div className="phone-fill">{children}</div>
      ) : (
        <div
          className="phone-scroll"
          onScroll={
            large ? (event) => setScrolled(event.currentTarget.scrollTop > LARGE_GONE) : undefined
          }
        >
          {large && headingElement}
          {children}
        </div>
      )}
      {foot}
    </section>
  );
}
