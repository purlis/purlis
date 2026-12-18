// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { SentSoFar } from "../bindings";

/**
 * **A start's steps in plain words** (#7865): what the status bar's last link and a chat's start
 * say for each step of the step contract (`crates/session-protocol/src/steps.rs`, `Name`), never
 * its name in the log. `stepWords.test.ts` holds this to every name the contract has.
 */
const SAID: Record<string, string> = {
  ssh_forward_open: "Opening the way to {pool}",
  engine_pin_check: "Checking {pool} is the machine you trusted",
  container_check: "Checking the runner on {pool}",
  runner_start: "Starting the runner on {pool}",
  link_dial: "Reaching {pool}",
  link_check: "Checking the link to {pool}",
  link_prepare: "Getting the link to {pool} ready",
  link_exec_spawn: "Starting the link on {pool}",
  link_handshake: "Greeting the runner on {pool}",
  first_link: "Linking to {pool}",
  profile_ready: "Getting the profile ready",
  hold_project: "Holding the project",
  code_send: "Sending the code to {pool}",
  start_program_call: "Starting the chat's program",
  harness_spawn: "Starting the chat",
  browser_engine_prepare: "Getting the browser ready",
  browser_engine_download: "Downloading the browser",
  browser_engine_start: "Starting the browser",
  browser_first_page: "Opening the browser's first page",
  view_first_frame: "Drawing the chat's first screen",
  profile_sign_in_start: "Starting the sign-in",
  profile_sign_in_address: "Getting the sign-in page",
  profile_sign_in_done: "Waiting for the sign-in to finish",
  image_pull: "Downloading the runner image to {pool}",
  link_wait: "Waiting for {pool} to link again…",
  code_resend: "Sending it again from the start",
};

/**
 * **Step `step` of pool `pool`'s start, in words**: one this window has no words for, from a newer
 * purlis, is shown as it is, never as a guess at what it does.
 */
export function stepSaid(step: string, pool: string): string {
  const said = SAID[step];
  return said === undefined ? step : said.replace("{pool}", pool);
}

/**
 * **How much of a step's send has gone** (#3070): a large first send to a runner says how far it
 * has got, so a send that takes minutes is seen moving. A send of a MiB or less says nothing.
 * Only one whose every byte has gone says so: the MiB are rounded, the bytes are not.
 *
 * **No finer unit for a small send** (#8498): a send of 2 MiB or less is gone in about a second
 * over every link measured (0.1 s a MiB in-process, 0.5 s through `docker exec` on CI), so a KiB
 * count would flash and vanish. One that stops moving is ended within half a minute and said
 * stalled with the KiB it got to (`code::Unread::Stalled`).
 */
export function sentSaid(sent: SentSoFar | null): string | undefined {
  if (sent === null || sent.of_mib < 2) return undefined;
  if (sent.all) return `${sent.of_mib} MiB sent, the runner is taking it in`;
  return `${sent.mib} of ${sent.of_mib} MiB`;
}
