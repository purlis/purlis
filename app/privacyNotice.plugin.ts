// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

/**
 * **The privacy notice, as `virtual:purlis-privacy`** (#10707): `PRIVACY.md` at the repository's
 * root, compiled into a page so that it is read offline. The window's build and the phone page's
 * (`ios/web/vite.config.ts`) both ship this one text.
 */
export function privacyNotice(): Plugin {
  const id = "virtual:purlis-privacy";
  const file = fileURLToPath(new URL("../PRIVACY.md", import.meta.url));
  return {
    name: "purlis-privacy-notice",
    resolveId: (asked) => (asked === id ? `\0${id}` : undefined),
    load(loading) {
      if (loading !== `\0${id}`) return undefined;
      this.addWatchFile(file);
      return `export const PRIVACY = ${JSON.stringify(readFileSync(file, "utf8"))};\n`;
    },
  };
}
