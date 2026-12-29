// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  Children,
  Fragment,
  isValidElement,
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
 * waits on its answer, is told.
 */
export function DialogEdge({
  of = "dialog",
  redraws,
  onClose,
  children,
}: {
  of?: string;
  redraws?: boolean;
  onClose?: () => void;
  children: ReactNode;
}) {
  /** The `of` it was closed at: nothing is said of that one again. */
  const [away, setAway] = useState<string>();
  return (
    <DrawingBoundary
      of={of}
      redraws={redraws}
      instead={(again) =>
        away === of ? null : (
          <Dialog
            title="This dialog hit an error"
            description="purlis could not draw it. The rest of the window goes on."
            onClose={() => {
              setAway(of);
              onClose?.();
            }}
            initialFocus="cancel"
            cancel={{ children: "Close" }}
            main={{ children: "Show it again", onPress: again }}
          />
        )
      }
    >
      {children}
    </DrawingBoundary>
  );
}

/**
 * **The dialogs a project or the window asks, each with a boundary of its own**, so one added to
 * the list has one without saying so. The one around them all draws them afresh once: a dialog
 * that throws as it closes takes its own boundary with it, and must not take what is under it.
 */
export function DialogEdges({ children }: { children: ReactNode }) {
  const each = flat(children);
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
