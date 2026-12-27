// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the phone says aloud over whichever screen is drawn** (#10101): what removing a pairing
 * came to. A screen reader hears a live region only where it was there before its words, and a
 * removal can change the whole screen, so the region is outside every one of them. It is marked as
 * an announcer, so an open question does not hide it.
 */
import type { ReactNode } from "react";

export function Announced({ said, children }: { said?: string; children: ReactNode }) {
  return (
    <>
      <p role="status" className="sr-only" data-live-announcer="true">
        {said}
      </p>
      {children}
    </>
  );
}
