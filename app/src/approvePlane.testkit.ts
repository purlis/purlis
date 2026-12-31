// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act } from "@testing-library/react";
import { SETTLE_MS } from "./noticeSettle";

/**
 * **Waits until the approval question on screen takes its yes** (#11035): it settles like an ask
 * does, so a test that answers it stands before it as long as a person must. In real time, since
 * the flows that meet the question run on real timers.
 */
export const questionSettles = () =>
  act(() => new Promise<void>((done) => setTimeout(done, SETTLE_MS + 50)));
