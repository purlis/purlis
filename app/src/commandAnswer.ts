// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** What a command answered, or a rejection holding the sentence it refused with. */
export async function answer<T>(
  asked: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>,
): Promise<T> {
  const said = await asked;
  if (said.status === "error") throw new Error(said.error);
  return said.data;
}

/** The sentence a rejection holds. */
export function whyOf(why: unknown): string {
  return why instanceof Error ? why.message : String(why);
}
