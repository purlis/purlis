// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Whether `element` is drawn**: not under `display: none` nor hidden by `visibility`. One that
 * is only fading in is drawn. A document that lays nothing out (a unit test's) cannot tell, and
 * draws everything.
 */
export function isDrawn(element: Element): boolean {
  return (
    typeof element.checkVisibility !== "function" ||
    element.checkVisibility({ visibilityProperty: true })
  );
}
