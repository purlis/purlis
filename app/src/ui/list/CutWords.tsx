// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { wordCut } from "./wordCut";

/** Not built yet: the prototype's way, one observer and a layout probe a name (#8116's red). */
export function CutRoom({ children }: { children: ReactNode }) {
  return <>{children}</>;
}

export function CutWords({ text, less = 0 }: { text: string; less?: number }) {
  const box = useRef<HTMLSpanElement>(null);
  const [drawn, setDrawn] = useState(text);
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const watch = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect.width ?? 0;
      void element.offsetWidth;
      const pen = document.createElement("canvas").getContext("2d");
      const measure = (t: string) => pen?.measureText(t).width ?? 0;
      setDrawn(wordCut(text, width - less, measure, "").drawn);
    });
    watch.observe(element);
    return () => watch.disconnect();
  }, [text, less]);
  return (
    <span data-scope="list" data-part="cut-words" ref={box}>
      <span aria-hidden="true">{drawn}</span>
    </span>
  );
}
