// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { THE_RUNS_RECORDED_FORGE } from "./harness.js";

/**
 * **The forge a scenario spec signs in to and lists from** (#1818): the seam in place of
 * github.com, which no run reaches.
 *
 * The app built with the `e2e` feature answers the window's native forge calls, and its token
 * sign-in's check, from the file `THE_RUNS_RECORDED_FORGE` (`src-tauri/src/e2eforge.rs`), in
 * the format of the core's `forge_contract` recordings. The exchanges here are built from those
 * very recordings (`crates/purlis-core/tests/forge_contract/`), so the spec and the core's own
 * tests answer the same calls the same way. The file is read for each request: a spec writes it
 * when it starts, and takes it back when it ends.
 */

const recordings = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
  "crates",
  "purlis-core",
  "tests",
  "forge_contract",
);

/** One recorded request and its answer, as a recording holds it. */
export type Exchange = {
  call: { endpoint: { rest: { method: null; path: string } }; fields: [] };
  reply: { code: number; out: string; err: string; status: number };
};

/** A field of a request's body, as a recording spells it: sent as text, or typed. */
export type Field = { text: [string, string] } | { typed: [string, string] };

/** Any recorded exchange: a write's method and fields, or a GraphQL document, as recorded. */
export type AnyExchange = {
  call: { endpoint: unknown; fields: Field[] };
  reply: { code: number; out: string; err: string; status?: number };
};

function recorded(path: string): Exchange[] {
  return (JSON.parse(readFileSync(join(recordings, path), "utf8")) as { exchanges: Exchange[] })
    .exchanges;
}

/** A request for `path` answered with `out`, shaped as the recordings shape theirs. */
function answering(path: string, out: unknown): Exchange {
  const [shape] = recorded("repolist/github/reachable.json");
  return {
    call: { ...shape.call, endpoint: { rest: { method: null, path } } },
    reply: { ...shape.reply, out: JSON.stringify(out) },
  };
}

/** GitHub's check of a pasted token: it is octocat's, with the scopes purlis needs. */
export function aGitHubTokenCheck(): Exchange[] {
  return recorded("accounts/github/token_check.json");
}

/** A repo as GitHub lists it: `full` is `owner/name`, `url` where it is cloned from. */
export type Repo = { full: string; url: string; top: string[] };

/** GitHub's list of what the account reaches, and each repo's top level for the probe. */
export function aGitHubListing(repos: Repo[]): Exchange[] {
  const [listing] = recorded("repolist/github/reachable.json");
  return [
    answering(
      listing.call.endpoint.rest.path,
      repos.map((repo, id) => ({
        id,
        name: repo.full.split("/")[1],
        full_name: repo.full,
        default_branch: "main",
        description: null,
        html_url: repo.url,
        ssh_url: "",
        topics: [],
      })),
    ),
    ...repos.map((repo) =>
      answering(`repos/${repo.full}/git/trees/main`, {
        sha: "e5bd3914e2e596debea16f433f57875b5b90bcd6",
        tree: repo.top.map((path) => ({ path, type: "blob" })),
        truncated: false,
      }),
    ),
  ];
}

/** GitLab's check of a pasted token on gitlab.com. */
export function aGitLabTokenCheck(): Exchange[] {
  return recorded("accounts/gitlab/token_check.json");
}

/**
 * **What the Work view's detail pane asks of issue 12 of `acme/api`** (W12, #738), on `forge`:
 * the item with its description (W11's `read`) and the repo's open milestones, both as the core's
 * contract recorded them, so the pane reads what the contract case reads.
 */
export function anIssuePaneRead(forge: "github" | "gitlab"): AnyExchange[] {
  return [
    ...(recorded(`${forge}/read.json`) as unknown as AnyExchange[]),
    ...(recorded(`${forge}/milestone_progress.json`) as unknown as AnyExchange[]),
  ];
}

/** The repo's open milestone `title` as the contract's listing records it. */
function listedMilestone(forge: "github" | "gitlab", title: string): Record<string, unknown> {
  const [listing] = recorded(`${forge}/milestone_progress.json`);
  const found = (JSON.parse(listing.reply.out) as Record<string, unknown>[]).find(
    (one) => one.title === title,
  );
  if (found === undefined) throw new Error(`the contract lists no milestone ${title} on ${forge}`);
  return found;
}

/**
 * **The save of issue 12 of `acme/api` the pane sends** (W12, #738) on `forge`, with only its
 * description, its labels and its milestone `title` (one of the open ones listed): exactly the
 * fields the adapters send, in their order, and the forge's answer, which is the contract's
 * `update` answer with those three changed. On GitLab the milestone's instance-wide id is asked
 * first, by the number it is listed by.
 */
export function anIssueSave(
  forge: "github" | "gitlab",
  change: { body: string; labels: string[]; milestone: string },
): AnyExchange[] {
  const exchanges = recorded(`${forge}/update.json`) as unknown as AnyExchange[];
  const write = exchanges[exchanges.length - 1];
  const milestone = listedMilestone(forge, change.milestone);
  const answer = JSON.parse(write.reply.out) as Record<string, unknown>;
  const answered = (fields: Record<string, unknown>) => ({
    ...write.reply,
    out: JSON.stringify({
      ...answer,
      ...fields,
      milestone: { ...(answer.milestone as object), ...milestone },
    }),
  });
  if (forge === "github")
    return [
      {
        call: {
          ...write.call,
          fields: [
            { text: ["body", change.body] },
            ...change.labels.map((label): Field => ({ text: ["labels[]", label] })),
            { typed: ["milestone", String(milestone.number)] },
          ],
        },
        reply: answered({
          body: change.body,
          labels: change.labels.map((name, id) => ({ id, name })),
        }),
      },
    ];
  const [byNumber] = exchanges;
  return [
    {
      call: {
        ...byNumber.call,
        endpoint: {
          rest: {
            method: null,
            path: `projects/acme%2Fapi/milestones?iids%5B%5D=${String(milestone.iid)}`,
          },
        },
      },
      reply: { ...byNumber.reply, out: JSON.stringify([milestone]) },
    },
    {
      call: {
        ...write.call,
        fields: [
          { text: ["description", change.body] },
          { text: ["labels", change.labels.join(",")] },
          { typed: ["milestone_id", String(milestone.id)] },
        ],
      },
      reply: answered({ description: change.body, labels: change.labels }),
    },
  ];
}

/** Has the run's forge answer `exchanges`, each as often as it is asked. */
export function theForgeAnswers(exchanges: (Exchange | AnyExchange)[]): void {
  writeFileSync(
    THE_RUNS_RECORDED_FORGE,
    JSON.stringify({ source: "a scenario spec's recorded forge", exchanges }),
  );
}

/** Takes the run's forge back: every native call is refused again. */
export function noForgeAnswers(): void {
  rmSync(THE_RUNS_RECORDED_FORGE, { force: true });
}
