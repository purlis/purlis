// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactNode } from "react";
import { LoaderCircle } from "lucide-react";

/**
 * **The pending family** (R-448, #8115, ADR 0104): a sentence saying what purlis is still
 * reading ("Reading the project…", "Finding files…"), with a turning mark before it. Drawn by its
 * parts (`data-scope="pending"`: the `root`, its `mark` and its `words`) in `pending.css`; a
 * screen imports this and never draws its own (`purlis/pending-family`). The Changes view and the
 * Explorer each kept a private copy of it until it moved here.
 *
 * **The one place in a view an animation earns its place.** A spinner here means "this is still
 * happening", which is a state no colour and no word can tell from "this stopped and nothing came
 * back", the reason the operator asked for motion on the pipelines. It is a state that ends, and
 * it is drawn at most twice. Reduced motion stops the spin and leaves the mark (the motion
 * tokens, `theme/motion.ts`).
 *
 * It keeps the window's classes for a view's sentence (`pending`, the mark's `node-icon` and
 * `spinning`), so where it stands lays it out and colours it as it always did: the Explorer's
 * line, the Changes view's muted line, a dialog's.
 */
export function Pending({
  secondary = false,
  children,
}: {
  /** Its words wear the secondary role (`ui-text-secondary`), as the Explorer's do; else the
   *  surface it stands in colours them (the Changes view's muted line). */
  secondary?: boolean;
  /** What is still being read, in a few words ending "…". */
  children: ReactNode;
}) {
  return (
    <p
      className={secondary ? "pending ui-text-secondary" : "pending"}
      data-scope="pending"
      data-part="root"
    >
      <LoaderCircle className="node-icon spinning" data-scope="pending" data-part="mark" />
      <span data-scope="pending" data-part="words">
        {children}
      </span>
    </p>
  );
}
