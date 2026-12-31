// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { PoolSetupNotRead } from "../bindings";
import { Notice } from "../Notice";

/**
 * **Pools being set up whose file can't be read** (ADR 0144), each by its file and why. The setup
 * under it is another, and goes on as if they weren't there.
 */
export function NotReadNotice({ files }: { files: readonly PoolSetupNotRead[] }) {
  if (files.length === 0) return null;
  return (
    <Notice
      cause="pool-setup.not-read"
      tone="trouble"
      title={
        files.length === 1
          ? "A pool you were setting up can't be read"
          : `${files.length} pools you were setting up can't be read`
      }
    >
      {files.map((one) => (
        <p key={one.file}>
          {one.file}: {one.why}
        </p>
      ))}
      <p>You can set up another pool here all the same.</p>
    </Notice>
  );
}
