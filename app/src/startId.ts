// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Crockford's base32, as a Start's id is spelled (`steps.rs`'s `StartId`). */
const BASE32 = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/**
 * **A new Start's id** (session protocol 1.98, #7865): minted as the person presses Start, so the
 * window's steps for that start and its dialog's read of them name the same Start. 26 characters
 * of Crockford's base32, the shape `StartId::parse` takes; random, not a ULID's time order, which
 * nothing reads of it.
 */
export function mintStartId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(26));
  return Array.from(bytes, (byte) => BASE32[byte % 32]).join("");
}
