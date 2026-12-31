// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What scrolls stops at its end; what does not scroll lets the wheel through** (#10940).
 *
 * `overscroll-behavior: none` stops macOS's bounce, and it also keeps the wheel in the box it is
 * on. The engines keep it there for a box with nothing to scroll too: a name cut by
 * `overflow: hidden`, or up and down in a code box that only scrolls sideways. So it is not
 * written on every element: this step of the build adds it to each rule that makes a box scroll,
 * on the axes the rule makes it scroll, where no one has to remember it.
 *
 * A rule that says its own `overscroll-behavior` is left as it is. What no stylesheet of ours says
 * scrolls is written by hand in `App.css`: the window, a `textarea`, the light editor's box. A
 * scroller given its `overflow` in a component's `style` would not be reached: give it a rule.
 */

/** As much of a PostCSS rule as this reads and writes. */
type Rule = {
  nodes: readonly { type: string; prop?: string; value?: string }[];
  /** Where it was written: Vite asks it of every declaration. */
  source?: object;
  append: (declaration: { prop: string; value: string; source?: object }) => unknown;
};

const scrolls = (overflow: string | undefined) => overflow === "auto" || overflow === "scroll";

/** The build's PostCSS step (`vite.config.ts`). */
export function stopsAtItsEnd() {
  return {
    postcssPlugin: "purlis-what-scrolls-stops-at-its-end",
    Rule(rule: Rule) {
      let across: string | undefined;
      let down: string | undefined;
      for (const { prop, value = "" } of rule.nodes) {
        // Its own say, or this step's: PostCSS comes back to a rule it has changed.
        if (prop?.startsWith("overscroll-behavior")) return;
        if (prop === "overflow") {
          const [first, second] = value.split(/\s+/);
          across = first;
          down = second ?? first;
        } else if (prop === "overflow-x") across = value;
        else if (prop === "overflow-y") down = value;
      }
      const none = (prop: string) =>
        rule.append({ prop, value: "none", ...(rule.source && { source: rule.source }) });
      if (scrolls(across) && scrolls(down)) none("overscroll-behavior");
      else if (scrolls(across)) none("overscroll-behavior-x");
      else if (scrolls(down)) none("overscroll-behavior-y");
    },
  };
}
