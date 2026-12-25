// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** What the phone is drawn in for each choice in its Settings (#10101). */
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { lookDrawn, lookOf, LOOKS } from "./look";

const phone = (light: boolean, moreContrast = false) => ({ light, moreContrast });

describe("the phone's theme", () => {
  it("follows the phone's light and dark where Settings says the same as the phone", () => {
    expect(lookDrawn("phone", phone(false))).toEqual({ theme: "purlis", appearance: "dark" });
    expect(lookDrawn("phone", phone(true))).toEqual({ theme: "purlis", appearance: "light" });
  });

  it("draws a named theme the same in light and dark", () => {
    for (const light of [false, true]) {
      expect(lookDrawn("purlis", phone(light))).toEqual({ theme: "purlis", appearance: "dark" });
      expect(lookDrawn("classic", phone(light))).toEqual({
        theme: "purlis-classic",
        appearance: "dark",
      });
    }
  });

  it("draws more contrast where the phone asks for it and the theme has it", () => {
    expect(lookDrawn("phone", phone(true, true)).appearance).toBe("light-high-contrast");
    expect(lookDrawn("purlis", phone(true, true)).appearance).toBe("dark-high-contrast");
    expect(lookDrawn("classic", phone(true, true)).appearance).toBe("dark");
  });

  it("names only themes and appearances purlis ships", () => {
    const built = JSON.parse(readFileSync(".storybook/built-in-themes.json", "utf8")) as Record<
      string,
      Record<string, unknown>
    >;
    for (const { value } of LOOKS)
      for (const light of [false, true])
        for (const more of [false, true]) {
          const { theme, appearance } = lookDrawn(value, phone(light, more));
          expect(Object.keys(built[theme] ?? {})).toContain(appearance);
        }
  });

  it("takes a choice it does not know as the phone's own", () => {
    expect(lookOf("classic")).toBe("classic");
    expect(lookOf("solarized")).toBe("phone");
    expect(lookOf(undefined)).toBe("phone");
  });
});
