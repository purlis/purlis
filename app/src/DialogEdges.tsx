// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  Children,
  Fragment,
  isValidElement,
  useEffect,
  useRef,
  useState,
  type ReactElement,
  type ReactNode,
} from "react";
import { DrawingBoundary } from "./DrawingBoundary";
import { OnlyInFront } from "./projectShown";
import { Dialog } from "./ui/dialog/Dialog";

/** Whichever of its ways out a dialog has: what its Cancel or its Close calls. */
type WaysOut = { onCancel?: () => void; onClose?: () => void };

/**
 * **One dialog's boundary** (#10944): a dialog that cannot be drawn is one that says so in its
 * place, and what is under it stays. Its Close is the part's own way out, so what opened it, or
 * waits on its answer, is told. Close also mounts the part anew: one that is always there and
 * opens its dialog itself (the palette, a proposed pin's review) goes on listening. If that fails
 * at once too, nothing more is said, so Close always closes.
 */
export function DialogEdge({
  of = "dialog",
  redraws,
  closeSays,
  onClose,
  children,
}: {
  of?: string;
  redraws?: boolean;
  /** What Close does here, as a sentence, where it answers something: said before it is pressed. */
  closeSays?: string;
  onClose?: () => void;
  children: ReactNode;
}) {
  /** It was closed, and what it holds has not been drawn since. */
  const [closed, setClosed] = useState(false);
  return (
    <DrawingBoundary
      of={of}
      redraws={redraws}
      instead={(again) =>
        closed ? null : (
          <DialogBroke
            onAgain={again}
            closeSays={closeSays}
            onClose={() => {
              setClosed(true);
              onClose?.();
              again();
            }}
          />
        )
      }
    >
      {children}
      {closed && <Drawn onDrawn={() => setClosed(false)} />}
    </DrawingBoundary>
  );
}

/** What stands where a dialog could not be drawn. Closed once: what its close shows (Settings, for
 *  a draft kept) closes the dialog it was pressed in, which is this one, still up. */
function DialogBroke({
  onAgain,
  closeSays,
  onClose,
}: {
  onAgain: () => void;
  closeSays?: string;
  onClose: () => void;
}) {
  const closed = useRef(false);
  return (
    <Dialog
      title="This dialog hit an error"
      description={["purlis could not draw it. The rest of the window goes on.", closeSays]
        .filter(Boolean)
        .join(" ")}
      onClose={() => {
        if (closed.current) return;
        closed.current = true;
        onClose();
      }}
      initialFocus="cancel"
      cancel={{ children: "Close" }}
      main={{ children: "Show it again", onPress: onAgain }}
    />
  );
}

/** Says once that what is beside it was drawn, its effects run: one that threw in them has taken
 *  this away with it first. */
function Drawn({ onDrawn }: { onDrawn: () => void }) {
  useEffect(() => {
    const said = setTimeout(onDrawn, 0);
    return () => clearTimeout(said);
  });
  return null;
}

/**
 * **The dialogs a project or the window asks, each with a boundary of its own**, so one added to
 * the list has one without saying so. **And each has a place of its own**, by where it is written:
 * a dialog that throws as it closes takes its own boundary with it, and ends at its place's, which
 * stays. So what is typed in one beside it stays too (#11035). A group written as one (a fragment,
 * a list) is one place. A place is there from the first dialog drawn in it: one that has held none
 * costs a project switch nothing.
 */
export function DialogEdges({ children }: { children: ReactNode }) {
  const places = (Array.isArray(children) ? (children as ReactNode[]) : [children]).map(flat);
  const [held, setHeld] = useState<ReadonlySet<number>>(new Set());
  const asked = places.flatMap((each, at) => (each.length > 0 && !held.has(at) ? [at] : []));
  if (asked.length > 0) setHeld(new Set([...held, ...asked]));
  return places.map((each, at) => (held.has(at) ? <Place key={at} each={each} /> : null));
}

/** One place in the list, which stays while nothing is asked in it: it draws what it holds afresh
 *  once. */
function Place({ each }: { each: readonly ReactElement[] }) {
  return (
    <DialogEdge of={each.map((one) => String(one.key)).join(" ")} redraws>
      {each.map((one) => {
        if (one.type === DialogEdge) return one;
        const { onCancel, onClose } = one.props as WaysOut;
        return (
          <DialogEdge key={one.key} onClose={onCancel ?? onClose}>
            {one}
          </DialogEdge>
        );
      })}
    </DialogEdge>
  );
}

/** **The dialogs a project asks**, only while it is in front (`OnlyInFront`). */
export function DialogsInFront({ children }: { children: ReactNode }) {
  return (
    <OnlyInFront>
      <DialogEdges>{children}</DialogEdges>
    </OnlyInFront>
  );
}

/** Every element of `children`, those in a fragment too, each with a key of its own place. */
function flat(children: ReactNode): ReactElement[] {
  return Children.toArray(children)
    .filter((one) => isValidElement(one))
    .flatMap((one) =>
      one.type === Fragment
        ? flat((one.props as { children?: ReactNode }).children).map((inner) => ({
            ...inner,
            key: `${one.key}${inner.key}`,
          }))
        : [one],
    );
}
