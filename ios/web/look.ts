// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Draws the page in the theme Settings names** (#10101), and draws it again as the iPhone goes
 * between light and dark or asks for more contrast. The themes are the bundle's own.
 */
import { themes } from "virtual:purlis-handed";
import { lookDrawn, type Look } from "../../app/src/phone/look";
import {
  drawIn,
  PREFERS_LIGHT,
  PREFERS_MORE_CONTRAST,
  systemAsksMoreContrast,
  systemIsLight,
  type Theme,
} from "../../app/src/theme/theme";

let drawn: Look = "phone";

function draw() {
  const { theme, appearance } = lookDrawn(drawn, {
    light: systemIsLight(),
    moreContrast: systemAsksMoreContrast(),
  });
  drawIn(themes[theme][appearance] as Theme);
}

/** Draws the page in `look` from now on. */
export function drawLook(look: Look) {
  drawn = look;
  draw();
}

for (const asked of [PREFERS_LIGHT, PREFERS_MORE_CONTRAST])
  matchMedia(asked).addEventListener("change", draw);
