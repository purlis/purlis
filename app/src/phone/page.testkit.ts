// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **A pushed screen of the phone has opened**, for the phone's stories. */
import { screen } from "storybook/test";
import { untilFocused, untilSettled } from "../stories.testkit";

/**
 * **The screen named `title` stands open**: the keyboard is on its heading, and its slide in has
 * ended (`phone-push`, `phone.css`). A story goes on only then (#10570): a part Chromium gives a
 * layer of its own while the screen still moves keeps the slide's fraction of a pixel once it
 * stands, so its edges came out soft or sharp by how far the slide was when the story typed.
 */
export async function untilPageOpened(title: string): Promise<void> {
  await untilFocused(
    () => screen.getByRole("heading", { level: 2, name: title }),
    `${title} opens with the keyboard on its heading`,
  );
  await untilSettled(screen.getByRole("region", { name: title }));
}
