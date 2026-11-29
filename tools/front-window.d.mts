// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { spawnSync } from "node:child_process";

export function pidOf(text: string): number | undefined;
export function nameOf(text: string): string | undefined;
export function frontPid(run?: typeof spawnSync): number | undefined;
export function frontApp(run?: typeof spawnSync): string;
export function bringToFront(
  pid: number,
  options?: {
    focusItself?: () => Promise<unknown>;
    run?: typeof spawnSync;
    settle?: (ms: number) => Promise<void>;
  },
): Promise<"already in front" | "activated itself" | "brought forward by System Events">;
