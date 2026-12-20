// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The layout file as the core would hold it after a window's writes** (#9988), for tests that
 * read what a change kept. A window writes only the keys it changed (`regions.ts`, `Patch`); the
 * core (`purlis_core::windowprefs::write_layout`) puts each into the file, takes out a key sent as
 * `null`, keeps every project the window did not send, and starts from the default arrangement
 * when there is no file. The dismissals are the core's own, and a window never sends them.
 */
export function heldAfter(
  file: Record<string, unknown> | undefined,
  patches: readonly Record<string, unknown>[],
): Record<string, unknown> {
  let held: Record<string, unknown> = file ?? { version: 2, regions: [] };
  for (const patch of patches) {
    const taken = Object.keys(patch).filter((key) => patch[key] === null);
    const next = Object.fromEntries(Object.entries(held).filter(([key]) => !taken.includes(key)));
    for (const [key, value] of Object.entries(patch)) {
      if (key === "dismissed" || value === null) continue;
      if (key === "projects" && isMap(value) && isMap(held.projects))
        next.projects = { ...held.projects, ...value };
      else next[key] = value;
    }
    held = next;
  }
  return held;
}

const isMap = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === "object" && !Array.isArray(value);
