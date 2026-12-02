// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Whether a model the app sent has the typed fixture's fields** (K1, #8136): V3's typed
 * fixture (`ReposView.fixtures.ts`) and the JSON the app sends, read field for field, so the
 * window's stories cannot drift from what the core says.
 *
 * Each object is read against its counterpart: the same field names, both ways, and the same
 * JSON type where neither is `null` (a field may be `null` on one side and set on the other). A
 * list's items are each read against the fixture's item of the same `kind`, else its first. Two
 * objects of different `kind`s are different variants of a union, which `bindings.ts` types and
 * core's `reposModel.rows.json` holds whole, so they are not compared here.
 */
export function unlike(typed: unknown, sent: unknown, at = "$"): string[] {
  if (typed === null || sent === null || typed === undefined || sent === undefined) return [];
  if (Array.isArray(typed) || Array.isArray(sent)) {
    if (!Array.isArray(typed) || !Array.isArray(sent)) return [`${at}: a list on one side only`];
    if (typed.length === 0) return [];
    return sent.flatMap((item, n) => unlike(counterpart(typed, item), item, `${at}[${n}]`));
  }
  if (typeof typed !== typeof sent) return [`${at}: ${typeof typed} typed, ${typeof sent} sent`];
  if (typeof typed !== "object") return [];
  const [ours, theirs] = [typed as Record<string, unknown>, sent as Record<string, unknown>];
  if (typeof ours.kind === "string" && typeof theirs.kind === "string" && ours.kind !== theirs.kind)
    return [];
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

/** The fixture's item `item` is read against: the one of its `kind`, else the first. */
function counterpart(typed: unknown[], item: unknown): unknown {
  const kind = (value: unknown) =>
    typeof value === "object" && value !== null ? (value as { kind?: unknown }).kind : undefined;
  return typed.find((one) => kind(one) !== undefined && kind(one) === kind(item)) ?? typed[0];
}
