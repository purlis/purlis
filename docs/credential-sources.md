# Where purlis's forge credential comes from

One login (ADR 0128, proposed in #7269): purlis holds the person's forge credential and acts with it for a chat; a chat
never holds the token. The forge proxy asks one question of one trait,
`CredentialSource::credential_for(host)` (`crates/purlis-core/src/forge/credential.rs`), and two
sources answer it.

## The two sources

| | Interactive sign-in | Token connection |
|---|---|---|
| For | A person in the window | A CI job, `purlis serve`, a pool runner, the operator's Secret |
| Where it is | The keyring (`purlis/@forge/<host>/<id>`, ADR 0077) | The process's environment, or a file a variable names |
| github.com | Device flow, client id only | `GH_TOKEN`, `GITHUB_TOKEN` |
| GitHub Enterprise Server | Device flow, through the application an owner registered on that host and the person pinned (`forge-registrations.json`) | `GH_ENTERPRISE_TOKEN` with `GH_HOST`; `GITHUB_TOKEN` with `GITHUB_SERVER_URL` |
| gitlab.com | PKCE, 2 h access token and a rotating refresh token | `GITLAB_TOKEN` with `GITLAB_HOST`; `CI_JOB_TOKEN` on gitlab.com's own CI |
| Self-hosted GitLab | PKCE, through the OAuth application a group owner or an administrator registered on that host and the person pinned | `GITLAB_TOKEN` with `GITLAB_HOST`; `CI_JOB_TOKEN` with `CI_SERVER_HOST` |
| Fallback | A pasted personal access token | Any host: `PURLIS_FORGE_TOKEN_<HOST>` |
| Renewal | Before it expires, without the person (`forge::credential::renewal`) | None for a per-job token; an expiry warning for a long-lived one |

`<HEX>` is the lower-case hex of the host's bytes (ADR 0128 D9.2): `github.com` is
`6769746875622e636f6d`. One host has one spelling, and no two hosts share one. Per host, in order, the
first variable that is set decides: `PURLIS_FORGE_TOKEN__<HEX>`, `PURLIS_FORGE_TOKEN_FILE__<HEX>` (a
path: a Kubernetes or CI secret mounted as a file), then the forge CLI's own variables above.
Both of the first two set is a refusal, and one set and empty is an error, never a fallback to the
next. `PURLIS_FORGE_TOKEN_EXPIRES_AT__<HEX>`, `PURLIS_FORGE_KIND__<HEX>` and `PURLIS_FORGE_ACCEPT__<HEX>`
(below) are the other names of a host; the window and `purlis doctor forge` show them, so nobody
computes one.

**A token is only offered to the host its variable names.**

| Variable | Offered to |
|---|---|
| `GITHUB_TOKEN`, `GH_TOKEN` | github.com, **only when `GITHUB_SERVER_URL` is unset or names github.com** |
| `GITHUB_TOKEN` | the host `GITHUB_SERVER_URL` names (Actions on GHES), never github.com |
| `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN` | the host `GH_HOST` names |
| `GITLAB_TOKEN` | the host `GITLAB_HOST` names, else the one `CI_SERVER_HOST` names; **no host named, no host** |
| `CI_JOB_TOKEN` | the host `CI_SERVER_HOST` names |

A variable that names a host that is not a host name names none, and nothing is offered on its
account.

## Token kinds, read from the token

Taken by the exact prefix and the shape that follows it (its characters and length), never by how it
begins. ADR 0128 D9.

| Token | From `GH_TOKEN`, `GITLAB_TOKEN` and the other CLI variables | From `PURLIS_FORGE_TOKEN__<HEX>` | Lifetime |
|---|---|---|---|
| `ghs_…` (an installation token; Actions' `GITHUB_TOKEN`) | taken | taken | Per job: never renewed, never warned about |
| `github_pat_…` fine-grained | taken | taken | Long-lived |
| `ghu_…`, `gho_…` | **refused** | taken | Per job (eight hours, and no refresh token here) |
| `ghp_…` classic | **refused** | **refused** | A classic token reaches every repository its owner can; use a fine-grained one |
| `ghr_…` refresh token | **refused** | **refused** | Not a credential for the API |
| `CI_JOB_TOKEN`, `glcbt-…` | taken | taken | Per job |
| `glpat-…` | taken | taken | Long-lived. A prefix cannot tell a personal, project and group access token apart |
| anything else | **refused** | refused unless `PURLIS_FORGE_ACCEPT__<HEX>` is `unrecognised` | Long-lived |

A host that is not github.com or gitlab.com, with a token of no known shape, needs
`PURLIS_FORGE_KIND__<HEX>` (`github` or `gitlab`). Where the variable, the hint, the shape and the
host name different forges the token is refused, never guessed at.

A long-lived token's expiry is not in the token. Give it as `PURLIS_FORGE_TOKEN_EXPIRES_AT__<HEX>`
(unix seconds, or like `2027-03-01T00:00:00Z`): within 14 days of it there is a warning
(`Expiry::Soon`), and after it there is no credential.

## The rule when both exist

**The mode picks the source, and it picks one.**

- **Interactive (the window):** the signed-in account only. A token in the environment is not read:
  a `GITHUB_TOKEN` exported in the shell the window was started from is nobody's choice of identity.
- **Headless (CI, `purlis serve`, a runner):** a token connection **for that host** wins. Only when
  none is given for it does the machine's signed-in account answer, if there is one.
- **No fallback after a failure.** A token that is given and unusable (not a token, expired, of the
  wrong forge) is the answer, and the sign-in is not tried in its place. A sign-in the forge ended is
  the answer, and no token connection stands in. Nothing falls back to a forge CLI's login (ADR 0070 §5).

## Renewal and the Notice

`Renewal::sweep` renews every signed-in grant with less than 15 minutes left (a request renews at
5), through the same refresher and the same locks as a request: one refresh at a time in a
process, and one at a time on the machine (`forge-refresh.lock`), so the window and a session host
never spend the same single-use refresh token. The rotated pair is written to the keyring **before**
the new token is used; if the keyring refuses, both pairs are held in memory, the write is tried
again first, and the spent refresh token is never sent. Sign-in and sign-out take the same lock, so
a renewal never writes the item back between their change and its own check. A renewal that cannot
take the machine lock is not made on macOS and Linux (it fails closed: the token in hand serves
while it lasts). **On Windows there is no machine lock**: purlis keeps no machine-level store there
(ADR 0031), so a renewal is one at a time within its process only, and the window and a session
host can spend the same refresh token. A renewal leaves a marker in the lock folder
(`forge-refresh-held-<hex>`: the account id and the process id), written under the lock before the
refresh token is sent and removed once the pair is in the keyring, so another process does not send
a refresh token the forge has spent. A renewal whose marker cannot be written is not made, and a
marker that cannot be read, or is not an account id and a process id, holds like a live one. A
marker is cleared when its process is gone, when it is older than 30 minutes (a reused process id,
or a host that went idle, never blocks renewal for good), and by a fresh sign-in or sign-out of its
account. A pair is written only over the refresh token it was made from, so a stale one never
overwrites a fresh sign-in or makes an item again that another process ended.

**Only the forge's word that the grant is over ends a sign-in**: `invalid_grant`, and GitHub's
`bad_refresh_token`. The account is marked signed out, its keyring item is deleted, and the window
is told once, which draws "Sign in again to `<host>`". Anything else (`invalid_client`,
`unauthorized_client`, a 5xx, a rate limit, a proxy, a network that is down) ends nothing: the
keyring item is kept, the token is used while it has time, the next try waits 30 seconds, then
longer, to 15 minutes, and after three failures in a row the window is told once (a Notice, "Sign in again").

**A renewal uses the client id the account signed in through**, never what the registrations say
now. If the host's pin is another application, or none, renewal stops, the item is kept, and the
window is told once, and told again if the pin moves again after it was put right; signing in again is
the person's press.

A token variable that is not text is an error, never unset; `GH_TOKEN` and `GITHUB_TOKEN` (and the
two enterprise variables) set to different tokens are refused, not ordered. `CI_JOB_TOKEN` is taken
without the length and character shapes only when it is `glcbt-` (any length), a JWT (GitLab's job
token in newer versions) or the original opaque 20-character token; any other value is held to the
shapes above like any token. The 4096-byte limit and the printable-characters check apply to every
token, a job's included. A chat is given
none of the connection variables, under `PURLIS_` or its old `CHARTER_` name.

## What is kept, and where

The token lives in the keyring or in the process's memory as a `SecretString`: zeroed when dropped,
kept out of the log from the moment it is read, in no `Debug` and no error. Nothing here writes one
to a file, an argument or an environment a chat reads.

**The one exception is a native SSH host's own token** (`forge::hostroute::credential`, #10267): a
machine with no desktop beside it has no keyring to rely on, so the token the person gave it is in a
`0600` file that every sandboxed chat is held out of, and that the host removes before it starts a
chat without the sandbox. It is a fine-grained GitHub token or a GitLab project token, never the
person's sign-in, and is served for the repos it was given for alone (ADR 0128, amended 2026-12-24).

## What `serve`, pool tools and the operator do today

- **`purlis serve`** touches no forge credential. A headless `serve` reads one through `Credentials`
  in headless mode.
- **Pool tools** (`app/src-tauri/src/pooltools.rs`) hand a runner chat's tool an installation token
  as `GH_TOKEN` (`forge::apptoken`). That is the per-agent token ADR 0128 replaces, so it is left
  for the proxy to remove rather than routed through here.
- **The operator** (`operator/`) is a workspace of its own that links nothing of `purlis-core`. It
  mints an installation token from the organisation's App Secret for a vouched runner and holds no
  person's credential. What it mints is a `ghs_` token, which a token connection reads as per-job.

## Which account, which repo, and the second token (slice G)

The signed-in source answers for a host. With more than one account on a host (a personal and an
enterprise-managed one), **a chat's route is for one repo and one account**, so it asks
`SignedIn::credential_of` (host and account id), never the first account on the host:

- **The repo is recorded by a press** (`forge::confirmed`, D4): a clone from the window, and *Trust
  this clone*, read the repo from the forge as the person and record its host, `owner/name` and
  numeric id in `forge-repos.json` beside the trust list (`push-remotes.json`). A repo is served only
  if both name it, by the forge's number: the number the proxy recorded for the chat's repo (never the
  entry's own, never the request's words) must be the confirmed one, so a repo that was renamed away
  and replaced under its old name by a new one with another number is not served, and a request
  with no number is refused. The address the trust list holds must still be the entry's. The port is
  part of the address: a token confirmed for `host:443` is not sent to `host:8443`, nor the other
  way. A clone made from the command line is outside both until it is trusted.
- **The account is the person's choice**, made on that press or after it in Settings › You › Accounts
  (*Account for each project*). One account on a host is the default and asks nothing. If the chosen
  account is signed out or gone, **no other account serves in its place**: the repo says so and the
  person signs it in again or chooses.
- **A headless runner has no press.** `forge::confirmed::headless_repos` reads the repos from the
  token connection's own configuration at start (`PURLIS_FORGE_REPOS`, a comma-separated list of
  `host/owner/name`, else the checkout's `origin`), in memory only, and fails closed on a list it
  cannot read. `forge::confirmed::reconcile` is the intersection with what a desktop confirmed, for a
  runner whose calls are forwarded.

**What a chat's route is given** is `forge::credential::chatroute::ChatRoute`, the credential source the
forge proxy asks. For a request it takes the chat's own clones (named when the chat starts), asks
`confirmed::serves` (the clone is trusted, the repo is in the list by numeric id, the application it
was recorded under is still the host's pin), then `confirmed::account_for` (one chosen account, signed
in, not holding `workflow`, **and with scopes the forge has said**, signed in through the host's
pinned application), then
`SignedIn::credential_of`. Every other case is `Unavailable`, which the proxy answers as a refusal.
Wiring it into the app's proxy listener is the listener slices' (A2, B); until then the app records
and lists, and nothing serves a chat. A GitHub account whose everyday token holds `workflow` (GitHub
folded it in) is refused by `SignedIn` itself, and the window draws a Notice from the account list.
**Unknown scopes fail closed**: a token whose scopes the forge never said (a fine-grained token has no
scopes header), and an everyday token whose read-back after a second grant failed or said nothing,
may hold `workflow`, so the account is served to no chat and a Notice says why, until a read-back
says what it holds. **A second sign-in's code stays approvable on GitHub after the person cancels or
purlis quits**, so the account records each code issued (`ci_flows`, in `forge-accounts.json`, one
entry per code with the time it lapses) and a sign-in made while any code is unexpired records its
scopes as not known too (a record that cannot be read counts as unexpired). A code GitHub says is
dead (it expired, was refused, or was used) ends **its own entry only**: while another is live, a
second token's clean read-back, a refusal or a sign-in leaves the scopes unknown, and the words say
to wait for the earlier code to expire (about how long, from the record).
**Once none is live, the app reads the scopes back itself** (ADR 0128, amendment 2026-12-02): the
renewal thread asks the forge what a browser sign-in's everyday token holds, every minute while its
scopes are unknown, and records the answer, so chats are served again without a new sign-in (#8664).
While a press is asking the forge for a code, an entry `starting` stands for it, so a read-back then
records nothing. A press while the account's code is still live shows that code again: the app never
asks GitHub for a second while one can be approved.

**A chat's sandbox keeps a forge's addresses from the chat** (`sandbox::forgedeny`): a name it resolves
to, and the ranges a forge publishes (GitHub's, vendored). **A forge with no published ranges** (GitLab,
a GitHub Enterprise Server host) **is not held by address while its lookups fail and nothing is live**:
only its names are refused, until a lookup answers. A lookup waits at most three seconds, and a
timeout is a failed lookup.

**The second token** (`forge::accounts::workflow`, D1.1 and D8.3) is the only credential that may
push a CI file on GitHub. The everyday sign-in never asks for `workflow`. On the person's press, the
first time a held CI-file push needs it, a second device sign-in asks for what the account holds and
`workflow`, and the result is its own keyring item (`purlis/@forge/<host>/<id>`, account
`workflow`). It is read only by `workflow::for_ci_push`, for a push the person approved, in the
app's own process; no chat's route reads it. It is kept as the pair GitHub's reply gives, and renewed before a held push when it is about to expire, as the everyday sign-in is (#8543); a renewal GitHub refuses ends it, and the ask says so. **Its caller is slice F2's held push** (the seam is the
ask's approval, which is not built yet): `for_ci_push` has no caller until then, and a scan
(`tests/it/provisioning_is_the_persons_press_in_the_window_only.rs`) fails if any source but the app
names it. If GitHub folds the scope into the everyday token, the
push is not offered. GitLab has no second token: its one `api` scope covers CI files, and the hold
and its Ask are the protection.

**Provisioning is the person's press, in the window** (D5): signing in, pinning an owner's
application, choosing an account, trusting a clone and the second token's sign-in all take a
`HostScope`, which a chat's process tree is refused, and their commands are in the window-only list.
