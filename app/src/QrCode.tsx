// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useMemo } from "react";
import { encode } from "uqr";
import { QR_INK, QR_PAPER } from "./theme/qr";

/** The clear space a reader needs around a code, in its own squares (ISO/IEC 18004). */
const QUIET = 4;

/**
 * **A QR code of `text`**, drawn here and sent nowhere: one path of squares on its own white
 * ground, the same under every theme, since a camera reads it and not the person. `label` is what
 * a screen reader hears; the text is never in it, nor anywhere else in the page.
 */
export function QrCode({ text, label }: { text: string; label: string }) {
  const { path, across } = useMemo(() => drawn(text), [text]);
  return (
    <svg
      className="qr-code"
      role="img"
      aria-label={label}
      viewBox={`0 0 ${across} ${across}`}
      shapeRendering="crispEdges"
    >
      <rect width={across} height={across} fill={QR_PAPER} />
      <path d={path} fill={QR_INK} />
    </svg>
  );
}

/** The code's dark squares as one path, a run of them at a time, and its width with the quiet
 *  space around it. */
export function drawn(text: string): { path: string; across: number } {
  const { data, size } = encode(text, { ecc: "M", border: QUIET });
  let path = "";
  data.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      if (!row[x]) continue;
      let end = x;
      while (row[end + 1]) end++;
      path += `M${x} ${y}h${end - x + 1}v1h-${end - x + 1}z`;
      x = end;
    }
  });
  return { path, across: size };
}
