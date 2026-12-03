// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ComponentPropsWithoutRef, ReactNode } from "react";

/**
 * **The explorer-head family** (N2.1 #8179, R-382, G-7; ADR 0104): the narrowed Explorer's head, one
 * quiet surface down to a rule, in its own theme role, `explorer-head`, with the hover and pressed
 * steps its buttons take (`explorer-head.css`). Drawn by its parts (`data-scope="explorer-head"`:
 * the `root` and, inside it, the `title-row`, the `name`, the `count`, each `line` and its
 * `line-end`); a screen draws it through this wrapper and never writes the scope itself
 * (`purlis/explorer-head-family`). The buttons on it are the real button family's.
 */
export function HeadSurface({
  children,
  ...rest
}: { children: ReactNode } & Pick<ComponentPropsWithoutRef<"section">, "aria-label">) {
  return (
    <section {...rest} data-scope="explorer-head" data-part="root">
      {children}
    </section>
  );
}

/** The head's parts: the title row and its name and count, each line and its end. */
export type HeadPartName = "title-row" | "name" | "count" | "line" | "line-end";

/** **One part of the head**, laid out by the family's stylesheet. */
export function HeadPart({
  part,
  children,
  ...data
}: {
  part: HeadPartName;
  children?: ReactNode;
  [data: `data-${string}`]: string | boolean | undefined;
}) {
  return (
    <div {...data} data-scope="explorer-head" data-part={part}>
      {children}
    </div>
  );
}
