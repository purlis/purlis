// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";

/**
 * **Which button started the work**, where an owner has one `busy` flag for several (#10789): the
 * one pressed is `pending`, and the others are `unavailable`. Say `press(which)` in the handler
 * that sets the flag. A press that starts nothing marks nothing, and the mark goes with the flag.
 */
export function usePressed<Which extends string>(
  busy: boolean,
): [Which | undefined, (which: Which) => void] {
  const [which, press] = useState<Which>();
  if (which !== undefined && !busy) press(undefined);
  return [busy ? which : undefined, press];
}
