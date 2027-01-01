// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The day of `at`, in seconds since 1970, as "25 January". */
export const daySaid = (at: number): string =>
  new Date(at * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long" });
