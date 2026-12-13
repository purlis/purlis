// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { LockForge, LockGap, LockRow } from "../bindings";

/**
 * **Lock rows as the core answers them** (G12a, #7208), one per state on each forge, for the
 * row's tests and stories. Stand-in repos and logins only.
 */

const HOST: Record<LockForge, string> = { github: "github.com", gitlab: "gitlab.com" };

const REQUEST: Record<LockForge, string> = {
  github: "pull request",
  gitlab: "merge request",
};

const RULE: Record<LockForge, string> = { github: "ruleset", gitlab: "protection rule" };

export const READ_AT = "2026-12-10T12:00:00Z";

function residuals(forge: LockForge): string[] {
  return [
    "A chat can delete a published release. Its tag stays.",
    "A chat can make a draft release on a tag that exists.",
    "A chat can edit a published release's notes.",
    `A chat can turn on auto-merge for a ${REQUEST[forge]}. The merge still waits for the protection.`,
    "A chat can start a workflow with a dispatch event.",
    `A chat can point a ${REQUEST[forge]} at a protected branch. It still cannot merge it.`,
  ];
}

export const BYPASS_SAYS =
  "Your sign-in can bypass the protection, so the forge does not stop a chat here. What purlis lets a chat send, and your press for a merge, a release or a CI file, stand in its place.";

function base(forge: LockForge, repo: string): LockRow {
  return {
    forge,
    host: HOST[forge],
    repo,
    who_acts: "the-person",
    state: "locked",
    person_can_bypass: false,
    gaps: [],
    residuals: residuals(forge),
    why: null,
    read_at: READ_AT,
    can_accept: true,
    kept: [],
  };
}

/** A gap as the core draws it: its words, whether it is accepted, and a key that names it. */
export function gapOf(says: string, accepted: boolean, by_default = false): LockGap {
  return { says, accepted, by_default, key: `key:${says}` };
}

/** A rule by its name, as the core says it: GitLab's name is already a noun. */
const A_RULE: Record<LockForge, string> = {
  github: "the ruleset branches",
  gitlab: "the protected branch main",
};

const A_TEAM: Record<LockForge, string> = {
  github: "The team with id 7",
  gitlab: "The group with id 7",
};

export function locked(forge: LockForge, repo = "acme/app"): LockRow {
  return base(forge, repo);
}

/** Locked except the person's own bypass, accepted by default. */
export function lockedExcept(forge: LockForge, repo = "acme/app"): LockRow {
  return {
    ...base(forge, repo),
    state: "locked_except",
    person_can_bypass: true,
    gaps: [gapOf(BYPASS_SAYS, true, true)],
  };
}

/** Locked except a gap the person accepted, and no bypass of their own. */
export function lockedExceptAccepted(forge: LockForge, repo = "acme/app"): LockRow {
  return {
    ...base(forge, repo),
    state: "locked_except",
    gaps: [gapOf(`${A_TEAM[forge]} can bypass ${A_RULE[forge]} at any time.`, true)],
  };
}

/** Not fully locked: an open gap, and no bypass of the person's own. */
export function notLocked(forge: LockForge, repo = "acme/app"): LockRow {
  return {
    ...base(forge, repo),
    state: "not_locked",
    gaps: [gapOf(`No active ${RULE[forge]} protects every tag.`, false)],
  };
}

/** Not fully locked, and the person's own sign-in can bypass too. */
export function notLockedPersonBypasses(forge: LockForge, repo = "acme/app"): LockRow {
  return {
    ...base(forge, repo),
    state: "not_locked",
    person_can_bypass: true,
    gaps: [
      gapOf(`No active ${RULE[forge]} protects every tag.`, false),
      gapOf(BYPASS_SAYS, true, true),
    ],
  };
}

export const NO_ACCOUNT_CHOSEN: Record<LockForge, string> = {
  github:
    "No GitHub account is chosen for this repo, so chats cannot act on it through purlis, and purlis does not read its lock. Choose the account that serves it.",
  gitlab:
    "No GitLab account is chosen for this repo, so chats cannot act on it through purlis, and purlis does not read its lock. Choose the account that serves it.",
};

/** A repo no account serves: its lock is not read, and it says why. */
export function notRead(forge: LockForge, repo = "acme/app"): LockRow {
  return {
    ...base(forge, repo),
    state: "not_read",
    who_acts: null,
    residuals: [],
    why: NO_ACCOUNT_CHOSEN[forge],
    read_at: null,
    can_accept: false,
  };
}

export const GITLAB_TAGS_REFUSED =
  "GitLab shows a project's protected tags only to a Maintainer, and your sign-in is not one here. purlis could not read this repo's protection: reading the protected tags of acme/app: GitLab answered 403 Forbidden.";

export const GITHUB_RULESET_REFUSED =
  "GitHub shows a ruleset's bypass list only to someone who can edit it, and your sign-in cannot here. purlis could not read this repo's protection: reading ruleset 7 of acme/app: GitHub answered 404 Not Found.";

export function cannotRead(forge: LockForge, repo = "acme/app"): LockRow {
  return {
    ...base(forge, repo),
    state: "cannot_read",
    why: forge === "gitlab" ? GITLAB_TAGS_REFUSED : GITHUB_RULESET_REFUSED,
    can_accept: false,
  };
}

/** The words of GitHub's every-write-deploy-key gap, as the core says them (#9449). */
export const DEPLOY_KEYS_SAYS =
  "Every write deploy key of this repo (2 today) can bypass the ruleset branches at any time. A new write deploy key reopens this.";

/** Not fully locked by every write deploy key, a gap the person can accept. */
export function notLockedByDeployKeys(repo = "acme/app"): LockRow {
  return {
    ...base("github", repo),
    state: "not_locked",
    gaps: [gapOf(DEPLOY_KEYS_SAYS, false)],
  };
}

/** When the person accepted a gap, in the fixtures. */
export const ACCEPTED_AT = "2026-12-10T11:00:00Z";

/** {@link notLockedByDeployKeys} once the person accepted the gap. */
export function deployKeysAccepted(repo = "acme/app"): LockRow {
  return {
    ...base("github", repo),
    state: "locked_except",
    gaps: [gapOf(DEPLOY_KEYS_SAYS, true)],
    kept: [{ says: DEPLOY_KEYS_SAYS, at: ACCEPTED_AT, current: true }],
  };
}

/** The words of the deploy-key gap once a third write deploy key was added. */
export const THREE_DEPLOY_KEYS_SAYS =
  "Every write deploy key of this repo (3 today) can bypass the ruleset branches at any time. A new write deploy key reopens this.";

/**
 * {@link deployKeysAccepted} after a third write deploy key was added (#9507): the gap reads open
 * again, and the acceptance of the old one is still kept, though the lock no longer reads it.
 */
export function deployKeysReopened(repo = "acme/app"): LockRow {
  return {
    ...base("github", repo),
    state: "not_locked",
    gaps: [gapOf(THREE_DEPLOY_KEYS_SAYS, false)],
    kept: [{ says: DEPLOY_KEYS_SAYS, at: ACCEPTED_AT, current: false }],
  };
}
