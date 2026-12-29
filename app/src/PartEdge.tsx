// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Children, Fragment, isValidElement, type ReactElement, type ReactNode } from "react";
import { DrawEdge, type DrawEdgeProps, type Fell } from "./DrawEdge";
import { Notice, type NoticeAction } from "./Notice";
import { OnlyInFront } from "./projectShown";
import { Button } from "./ui/button/Button";
import { Dialog } from "./ui/dialog/Dialog";

/**
 * **The window's edges** (#10944): where an error thrown while drawing is held, and what the part
 * it took down says. `DrawEdge.tsx` holds the error; these are the few places it is used, from
 * the inside out:
 *
 * | Edge | Where | What stays |
 * |---|---|---|
 * | a pane | `LayoutPanes` | the tab's other panes |
 * | a tab's layout | `TabPanes`, around `LayoutPanes` | the strip, the side columns |
 * | a side view | `RegionFrame`'s `ViewHost` | the other views, the panes |
 * | a dialog's content | the dialog family's `DialogFrame` | the dialog's Close |
 * | a dialog itself | {@link DialogsInFront}, and {@link DialogEdges} in `App` | everything under it |
 * | a Settings page | `SettingsTab` | Settings' own list of pages |
 * | Settings | `Cover` | Settings' head, with Done |
 * | a project | `App`, around `PlaneView` | the title bar, the rail, the other projects |
 * | the window | `main.tsx`, {@link LastPage} | nothing: a page with Reload window |
 *
 * `edges.guard.test.tsx` fails on a kind of pane or view that is drawn outside them.
 */
type PartEdgeProps = Omit<DrawEdgeProps, "fallback"> & {
  /** The part, as the sentence names it: "this pane". */
  what: string;
  /** What the notice is about, stably (`Notice`'s `cause`). */
  cause: string;
  /** What the person may fear and need not, said after what happened. */
  more?: string;
  /** The way out beside Try again, where the part's place has one. */
  way?: NoticeAction;
  /** The part's own frame, drawn around what it says, so its place is still a place: clicked,
   *  dropped on and measured as it was. */
  frame?: (said: ReactNode) => ReactNode;
};

/** **A part of the window with an edge of its own**: fallen, it is a notice in its place. */
export function PartEdge({ what, cause, more, way, frame, ...edge }: PartEdgeProps) {
  return (
    <DrawEdge
      {...edge}
      fallback={({ reason, again, landing }) => {
        const said = saidOf(what, reason);
        const notice = (
          <div ref={landing} className="part-fell" role="group" aria-label={said} tabIndex={-1}>
            <Notice
              cause={`not-drawn:${cause}`}
              tone="trouble"
              fixes={[{ label: "Try again", onPress: again }, ...(way === undefined ? [] : [way])]}
            >
              {said}
              {more !== undefined && ` ${more}`}
            </Notice>
          </div>
        );
        return frame === undefined ? notice : frame(notice);
      }}
    />
  );
}

/** What happened, and the error's own words for why (`docs/ui-copy.md`). */
function saidOf(what: string, reason: string): string {
  return `purlis could not draw ${what}${reason === "" ? "" : `: ${reason}`}.`;
}

/** Whichever of its ways out a dialog has: what its Cancel or its Close calls. */
type WaysOut = { onCancel?: () => void; onClose?: () => void };

/**
 * **One dialog's edge**, around the part that asks it: an error in what the dialog holds is the
 * dialog family's to hold, and one in the part itself is held here, as a dialog in its place.
 * Its Close is the part's own way out, so what opened it is told; a part with none is drawn again
 * as new, which closes it.
 */
export function DialogEdge({ onClose, children }: { onClose?: () => void; children: ReactNode }) {
  return (
    <DrawEdge
      fallback={(fell) => (
        <FellDialog
          fell={fell}
          onClose={() => {
            if (onClose === undefined) return fell.close();
            fell.putAway();
            onClose();
          }}
        />
      )}
    >
      {children}
    </DrawEdge>
  );
}

function FellDialog({ fell, onClose }: { fell: Fell; onClose: () => void }) {
  return (
    <Dialog
      title="Dialog not drawn"
      onClose={onClose}
      initialFocus="cancel"
      cancel={{ children: "Close" }}
      main={{ children: "Try again", onPress: fell.again }}
      description={saidOf("this dialog", fell.reason)}
    />
  );
}

/**
 * **The dialogs a project or the window asks, each with an edge of its own**, so one added to the
 * list has one without saying so. Around them all, an edge that draws them again once: a dialog
 * that fails as it closes takes its own edge with it, and must not take what is under it.
 */
export function DialogEdges({ children }: { children: ReactNode }) {
  const each = flat(children);
  return (
    <DrawEdge
      redraws
      resetOn={each.map((one) => String(one.key)).join(" ")}
      fallback={(fell) => <FellDialog fell={fell} onClose={fell.putAway} />}
    >
      {each.map((one) => {
        if (one.type === DialogEdge) return one;
        const { onCancel, onClose } = one.props as WaysOut;
        return (
          <DialogEdge key={one.key} onClose={onCancel ?? onClose}>
            {one}
          </DialogEdge>
        );
      })}
    </DrawEdge>
  );
}

/** **The dialogs a project asks**, only while it is in front (`OnlyInFront`), each at its edge. */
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

/**
 * **The window's last edge**: what stands when nothing nearer could hold the error, never an
 * empty window. It is drawn from as little as can be, since what failed may be anything the
 * window draws with. The chats
 * go on: their programs are the session host's, not the page's.
 */
export function LastPage({
  children,
  reload = () => window.location.reload(),
}: {
  children: ReactNode;
  reload?: () => void;
}) {
  return (
    <DrawEdge
      takesKeyboard
      fallback={({ reason, landing }) => (
        <main className="window-fell" data-tauri-drag-region>
          <div ref={landing} role="group" aria-labelledby="window-fell" tabIndex={-1}>
            <h1 id="window-fell" className="ui-text-title">
              purlis could not draw this window
            </h1>
            {reason !== "" && <p className="ui-text-secondary">{`${reason}.`}</p>}
            <p className="ui-text-body">
              Your chats were not stopped. Reload the window to get back to them.
            </p>
            <Button variant="primary" onPress={reload}>
              Reload window
            </Button>
          </div>
        </main>
      )}
    >
      {children}
    </DrawEdge>
  );
}
