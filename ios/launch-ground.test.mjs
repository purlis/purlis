// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { colourSet, groundOf, THEME } from "./launch-ground.mjs";

test("the launch ground is the default theme's first appearance's surface, from its palette", () => {
  const theme = JSON.parse(readFileSync(THEME, "utf8"));
  const first = theme.appearances[0];
  assert.equal(first.id, "dark");
  const named = first.tokens["surface.base"];
  assert.equal(groundOf(theme), (theme.palette[named] ?? named).toLowerCase());
});

test("a colour written in the token itself is taken as it is", () => {
  const theme = { palette: {}, appearances: [{ id: "a", tokens: { "surface.base": "#ABCDEF" } }] };
  assert.equal(groundOf(theme), "#abcdef");
});

test("a ground that is no opaque colour stops the build", () => {
  const see = (base) => ({ palette: {}, appearances: [{ id: "a", tokens: { "surface.base": base } }] });
  assert.throws(() => groundOf(see("#12345678")), /not an opaque colour/);
  assert.throws(() => groundOf(see(undefined)), /not an opaque colour/);
  assert.throws(() => groundOf({ appearances: [] }), /no appearance/);
});

test("the colour set holds the colour's three parts in sRGB", () => {
  const { components, "color-space": space } = colourSet("#17171b").colors[0].color;
  assert.equal(space, "srgb");
  assert.deepEqual(components, { red: "0x17", green: "0x17", blue: "0x1B", alpha: "1.000" });
});
