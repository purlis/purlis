// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The page's words are as large as the iPhone's text size asks** (Dynamic Type), from its start
 * and whenever the person changes it. WebKit draws the font `-apple-system-body` at that size, and
 * only an element can wear it, so one is measured and `phone.css` sizes the root by it.
 */
export function followTextSize() {
  // Another browser has no such font, and the page keeps iOS's usual size.
  if (!CSS.supports("font", "-apple-system-body")) return;
  const worn = document.createElement("div");
  worn.className = "phone-text-size";
  worn.ariaHidden = "true";
  document.body.append(worn);
  const measure = () =>
    document.documentElement.style.setProperty("--phone-text", getComputedStyle(worn).fontSize);
  measure();
  new ResizeObserver(measure).observe(worn);
}
