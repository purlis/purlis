// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** When something left, in this device's own words for a date and a time. */
export function when(at: string): string {
  const date = new Date(at);
  return Number.isNaN(date.getTime())
    ? at
    : date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}
