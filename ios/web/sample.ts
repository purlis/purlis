// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The demo's inbox**: a fixed snapshot, in the shape the client protocol sends one
 * (`crates/client-protocol`, `Snapshot`). Rust reads it as one on the phone (`bridge.ts`), so
 * it cannot drift from the protocol unseen. Every name in it is made up.
 */

export interface Choice {
  id: string;
  label: string;
  allows: boolean;
}

export interface Ask {
  project: string;
  ask: string;
  chat: number;
  digest: string;
  chain?: string[];
  says: string;
  choices?: Choice[];
  answer_on_your_computer?: boolean;
  risk?: string;
  since?: number;
}

export interface Chat {
  chat: string;
  project: string;
  number?: number;
  run?: string;
  state: string;
}

export interface Snapshot {
  home: string;
  store: string;
  epoch: string;
  revision: number;
  now: number;
  chats: Chat[];
  asks: Ask[];
}

const ONCE: Choice[] = [
  { id: "deny", label: "Deny", allows: false },
  { id: "allow-once", label: "Allow once", allows: true },
];

const NOW = 1_780_000_000;

export const SAMPLE: Snapshot = {
  home: "01J0000000000000000000HME0",
  store: "01J0000000000000000000STR0",
  epoch: "01J0000000000000000000EPC0",
  revision: 12,
  now: NOW,
  asks: [
    {
      project: "bakery",
      ask: "ask-1",
      chat: 4,
      digest: "d1",
      chain: ["Order page"],
      says: "Run npm install in bakery/shop",
      choices: ONCE,
      since: NOW - 120,
    },
    {
      project: "bakery",
      ask: "ask-2",
      chat: 7,
      digest: "d2",
      chain: ["Opening hours", "Translations"],
      says: "Push the branch opening-hours to the shop's repository, a long line that has to wrap on a phone and never push the page sideways",
      choices: ONCE,
      risk: "Reaches the network",
      since: NOW - 900,
    },
    {
      project: "library",
      ask: "ask-3",
      chat: 2,
      digest: "d3",
      chain: ["Catalogue import"],
      says: "Use the password for the catalogue",
      answer_on_your_computer: true,
      since: NOW - 3_600,
    },
  ],
  chats: Array.from({ length: 60 }, (_, at) => ({
    chat: `01J000000000000000000CHT${String(at).padStart(2, "0")}`,
    project: at % 3 === 0 ? "library" : "bakery",
    number: at + 1,
    run: `run-${at}`,
    state: at % 4 === 0 ? "ended" : "running",
  })),
};
