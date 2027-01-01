// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the phone is drawn in** (#10101): the theme Settings names, as the phone design's
 * "Colour, themes and motion" has it. Light and dark follow the iPhone unless Settings names a
 * theme, which draws its own first appearance, dark, as a pick of it does in the window. A phone
 * that asks for more contrast gets it where the theme has it.
 */
import { CLASSIC, CLASSIC_THEME, DEFAULT_THEME, PURLIS } from "../theme/theme";

/** What Settings may name: the phone's own, or a built-in theme. */
export type Look = "phone" | "purlis" | "classic";

/** The choices, in the order Settings lists them, each theme by its own name. */
export const LOOKS: readonly { value: Look; label: string }[] = [
  { value: "phone", label: "Same as the phone" },
  { value: "purlis", label: DEFAULT_THEME.name },
  { value: "classic", label: CLASSIC_THEME.name },
];

/** The choice `kept` names; the phone's own where it names none this app knows. */
export const lookOf = (kept: string | undefined): Look =>
  LOOKS.find((one) => one.value === kept)?.value ?? "phone";

/** The built-in theme and the appearance of it that `look` draws, by their ids. */
export function lookDrawn(
  look: Look,
  phone: { light: boolean; moreContrast: boolean },
): { theme: string; appearance: string } {
  if (look === "classic") return { theme: CLASSIC, appearance: "dark" };
  const appearance = look === "phone" && phone.light ? "light" : "dark";
  return {
    theme: PURLIS,
    appearance: phone.moreContrast ? `${appearance}-high-contrast` : appearance,
  };
}
