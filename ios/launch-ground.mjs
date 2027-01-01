// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The launch screen's colour (#9910): the ground of the theme the app comes up in, Purlis's dark
// appearance, and its light one where the phone is light (#10101), read from the theme's own data file and
// written as the asset catalog colour `LaunchGround` that `App/Info.plist` names. No colour is
// written in ios/: a theme is the one place colours live (CLAUDE.md).
//
//   node ios/launch-ground.mjs <out-dir>
//       writes <out-dir>/Assets.xcassets
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

export const THEME = fileURLToPath(
  new URL("../crates/purlis-core/src/theme/built-in/purlis/theme.json", import.meta.url),
);

/** The token the page's body is drawn on (`phone.css`), so the launch screen is the same ground. */
export const GROUND = "surface.base";

/** The ground of `theme`'s appearance `id` as `#rrggbb`, a palette name followed to its colour. */
export function groundOf(theme, id = "dark") {
  const first = (theme.appearances ?? []).find((one) => one.id === id);
  if (first === undefined) throw new Error(`the theme has no appearance ${id}`);
  const named = first.tokens?.[GROUND];
  const colour = theme.palette?.[named] ?? named;
  if (typeof colour !== "string" || !/^#[0-9a-f]{6}$/i.test(colour))
    throw new Error(`${GROUND} in ${first.id} is ${JSON.stringify(named)}, not an opaque colour`);
  return colour.toLowerCase();
}

/** The asset catalog colour set's `Contents.json` for `dark`, and `light` where the phone is, in
 *  sRGB. */
export function colourSet(dark, light) {
  const colour = (hex) => {
    const part = (at) => `0x${hex.slice(at, at + 2).toUpperCase()}`;
    return {
      "color-space": "srgb",
      components: { red: part(1), green: part(3), blue: part(5), alpha: "1.000" },
    };
  };
  const inLight = [{ appearance: "luminosity", value: "light" }];
  return {
    colors: [
      { idiom: "universal", color: colour(dark) },
      { idiom: "universal", appearances: inLight, color: colour(light) },
    ],
    info: { author: "xcode", version: 1 },
  };
}

function write(dir, value) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "Contents.json"), `${JSON.stringify(value, null, 2)}\n`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const out = process.argv[2];
  if (out === undefined) {
    console.error("usage: node ios/launch-ground.mjs <out-dir>");
    process.exit(2);
  }
  const catalog = join(out, "Assets.xcassets");
  write(catalog, { info: { author: "xcode", version: 1 } });
  const theme = JSON.parse(readFileSync(THEME, "utf8"));
  write(
    join(catalog, "LaunchGround.colorset"),
    colourSet(groundOf(theme), groundOf(theme, "light")),
  );
}
