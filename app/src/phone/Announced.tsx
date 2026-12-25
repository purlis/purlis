// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactNode } from "react";

/** The phone's screens, `children`, and what is said aloud over them. */
export function Announced({ children }: { said?: string; children: ReactNode }) {
  return <>{children}</>;
}
