// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The layout file as the core would hold it after a window's writes** (#9988), for tests that
 * read what a change kept. A window writes only the keys it changed (`regions.ts`, `Patch`); the
 * core (`purlis_core::windowprefs::write_layout`) puts each into the file, takes out a key sent as
 * `null`, and keeps every project the window did not send. The dismissals are the core's own: a
 * patch's are dropped, `null` or not. With no file, or one not in force (a version it does not
 * read, or no `regions` list), it starts from the default arrangement, keeping only that file's
 * dismissals and projects. The bounds on the projects and on the file are not modelled.
 * `layoutFile.fixtures.test.ts` pins each rule.
 */
export function heldAfter(
  file: Record<string, unknown> | undefined,
  patches: readonly Record<string, unknown>[],
): Record<string, unknown> {
  let held = inForce(file);
  for (const patch of patches) {
    const next = new Map(Object.entries(held));
    for (const [key, value] of Object.entries(patch)) {
      if (key === "dismissed") continue;
      if (value === null) next.delete(key);
      else if (key === "projects" && isMap(value) && isMap(held.projects))
        next.set(key, { ...held.projects, ...value });
      else next.set(key, value);
    }
    held = Object.fromEntries(next);
  }
  return held;
}

/** The file a patch goes onto: `file` when it is in force, else the default arrangement with
 *  what the core carries over from it. */
function inForce(file: Record<string, unknown> | undefined): Record<string, unknown> {
  if (
    file !== undefined &&
    (file.version === 1 || file.version === 2) &&
    Array.isArray(file.regions)
  )
    return file;
  const fresh: Record<string, unknown> = { version: 2, regions: [] };
  for (const key of ["dismissed", "projects"])
    if (file !== undefined && Object.prototype.hasOwnProperty.call(file, key))
      fresh[key] = file[key];
  return fresh;
}

const isMap = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === "object" && !Array.isArray(value);
