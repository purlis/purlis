// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactNode } from "react";
import { Dialog } from "./Dialog";
import type { Going, Staying } from "./confirmWords";

export interface ConfirmListProps {
  title: string;
  description: ReactNode;
  act: string;
  goes: readonly Going[];
  stays: readonly Staying[];
  bytes: number;
  unmeasured: number;
  onAct: () => Promise<unknown>;
  onClose: () => void;
  returnTo?: readonly (() => HTMLElement | null)[];
}

export function ConfirmList({ title, description, onClose }: ConfirmListProps) {
  return <Dialog title={title} description={description} onClose={onClose} />;
}
