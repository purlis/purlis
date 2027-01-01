// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [PROBE-10589] On this measuring branch only, never merged: `scale.yml`'s three window runs each
// start the probe instead, on the scenario run's own small project. Which of its parts is told by
// what the workflow sets for each.
import process from "node:process";

process.env.PROBE_PART ??=
  process.env.PURLIS_SCALE_RUN !== "chat-events"
    ? "inpage"
    : process.env.PURLIS_E2E_CHAT_EVENTS_MS === undefined
      ? "driver"
      : "steps";

const { config: base } = await import("./wdio.conf.js");

export const config: WebdriverIO.Config = {
  ...base,
  specs: ["./specs/open-probe.e2e.ts"],
  exclude: [],
  specFileRetries: 0,
  mochaOpts: { ...base.mochaOpts, timeout: 19 * 60_000 },
};
