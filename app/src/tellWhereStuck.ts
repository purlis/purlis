// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands } from "./bindings";
import { hearWhereStuck } from "./ui/gettingStuck";

/**
 * **Tells the core where the person gets stuck** (#10805), from the window's start: a screen and a
 * kind. The core counts it only under a standing yes to Usage data, and a tell that fails is let go.
 */
export function tellWhereStuck() {
  hearWhereStuck((screen, stuck) => void commands.gotStuck(screen, stuck).catch(() => undefined));
}
