// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * What `withGlobalTauri` puts on the window, as much of it as the scenario tests use.
 *
 * Only a build made with `tauri.e2e.conf.json` has it, which is why this lives beside the
 * scenario tests and not in the app's own types: nothing the operator is given carries it.
 */
declare global {
  interface Window {
    __TAURI__: {
      core: { invoke: (command: string, args?: unknown) => Promise<unknown> };
      /** What the app menu says as an event, sent the way the core sends it (SE-23). */
      event: {
        emit: (event: string, payload?: unknown) => Promise<void>;
        /** Sends `event` to the window `target` alone, as the core's `emit_to` does. */
        emitTo: (target: string, event: string, payload?: unknown) => Promise<void>;
        /** Hears `event` as the window does, until the returned stop is called. */
        listen: <T>(event: string, heard: (event: { payload: T }) => void) => Promise<() => void>;
      };
      window: {
        getCurrentWindow: () => {
          close: () => Promise<void>;
          show: () => Promise<void>;
          /** Activates the app and makes the window key: no Apple Event, so no Automation grant. */
          setFocus: () => Promise<void>;
        };
      };
    };
  }
}

export {};
