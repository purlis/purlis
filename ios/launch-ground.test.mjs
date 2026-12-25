// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { colourSet, groundOf, THEME } from "./launch-ground.mjs";

test("the launch ground is the default theme's surface, dark and light, from its palette", () => {
  const theme = JSON.parse(readFileSync(THEME, "utf8"));
  for (const id of ["dark", "light"]) {
    const named = theme.appearances.find((one) => one.id === id).tokens["surface.base"];
    assert.equal(groundOf(theme, id), (theme.palette[named] ?? named).toLowerCase());
  }
  assert.notEqual(groundOf(theme, "dark"), groundOf(theme, "light"));
});

test("a colour written in the token itself is taken as it is", () => {
  const theme = { palette: {}, appearances: [{ id: "dark", tokens: { "surface.base": "#ABCDEF" } }] };
  assert.equal(groundOf(theme), "#abcdef");
});

test("a ground that is no opaque colour stops the build", () => {
  const see = (base) => ({ palette: {}, appearances: [{ id: "dark", tokens: { "surface.base": base } }] });
  assert.throws(() => groundOf(see("#12345678")), /not an opaque colour/);
  assert.throws(() => groundOf(see(undefined)), /not an opaque colour/);
  assert.throws(() => groundOf({ appearances: [] }), /no appearance/);
});

test("the colour set holds the colour's three parts in sRGB", () => {
  const [dark, light] = colourSet("#17171b", "#f7f7fd").colors;
  assert.equal(dark.color["color-space"], "srgb");
  assert.deepEqual(dark.color.components, {
    red: "0x17",
    green: "0x17",
    blue: "0x1B",
    alpha: "1.000",
  });
  assert.equal(dark.appearances, undefined);
  assert.deepEqual(light.appearances, [{ appearance: "luminosity", value: "light" }]);
  assert.equal(light.color.components.blue, "0xFD");
});
