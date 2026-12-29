// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="vite/client" />

/** purlis's own LICENSE and NOTICE, as `vite.config.ts` reads them from the repository's root. */
declare module "virtual:purlis-licence" {
  export const LICENSE: string;
  export const NOTICE: string;
}

/** The privacy notice, `PRIVACY.md` at the repository's root, as `vite.config.ts` reads it. */
declare module "virtual:purlis-privacy" {
  export const PRIVACY: string;
}
