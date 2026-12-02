// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Whether a model the app sent has the typed fixture's fields** (K1, #8136): V3's typed
 * fixture (`ReposView.fixtures.ts`) and the JSON the app sends, read field for field, so the
 * window's stories cannot drift from what the core says.
 *
 * Each object is read against its counterpart: the same field names, both ways, and the same
 * JSON type. Where the typed side has nothing to read a sent value against, the value is named
 * as not covered: a list the fixture leaves empty, an object or list where the fixture has
 * `null`, and a `kind` (a variant of a union) the fixture never shows. A `null` sent where the
 * fixture has a value, and a scalar sent where it has `null`, are a nullable field's two sides.
 * A list's items are each read against the fixture's item they are least unlike.
 *
 * What the app did not send is not read: a list it sent empty says nothing of its items' fields.
 */
export function unlike(typed: unknown, sent: unknown, at = "$"): string[] {
  if (sent === null || sent === undefined) return [];
  if (typed === null || typed === undefined)
    return typeof sent === "object" ? [`${at}: sent, not covered by the typed fixture`] : [];
  if (Array.isArray(typed) || Array.isArray(sent)) {
    if (!Array.isArray(typed) || !Array.isArray(sent)) return [`${at}: a list on one side only`];
    if (sent.length === 0) return [];
    if (typed.length === 0) return [`${at}: sent, not covered by the typed fixture`];
    return sent.flatMap((item, n) => closest(typed, item, `${at}[${n}]`));
  }
  if (typeof typed !== typeof sent) return [`${at}: ${typeof typed} typed, ${typeof sent} sent`];
  if (typeof typed !== "object") return [];
  const [ours, theirs] = [typed as Record<string, unknown>, sent as Record<string, unknown>];
  if (typeof theirs.kind === "string" && ours.kind !== theirs.kind)
    return [`${at}: kind "${theirs.kind}" sent, not in the typed fixture`];
  const missing = Object.keys(theirs)
    .filter((key) => !(key in ours))
    .map((key) => `${at}.${key}: sent, not in the typed fixture`);
  const extra = Object.keys(ours)
    .filter((key) => !(key in theirs))
    .map((key) => `${at}.${key}: in the typed fixture, not sent`);
  const within = Object.keys(ours)
    .filter((key) => key in theirs)
    .flatMap((key) => unlike(ours[key], theirs[key], `${at}.${key}`));
  return [...missing, ...extra, ...within];
}

/** How `item` is unlike the fixture's item it is least unlike. */
function closest(typed: unknown[], item: unknown, at: string): string[] {
  return typed
    .map((one) => unlike(one, item, at))
    .reduce((best, now) => (now.length < best.length ? now : best));
}
