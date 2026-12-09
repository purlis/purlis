# Amendment 2026-12-09: GitLab access sets nothing up and only removes

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), "Migration", and
the amendment of 2026-11-29, "pool setup's identity step is forge sign-in", where it said "the
core's refused setup functions and their commands stay until the switch goes". From G8 of #7133,
after #7215 was closed as superseded by this record.

## What changes

The GitLab vault-token route of #7230 (a GitLab token the person kept in a persona's vault, handed
to the chat's `glab` by a tool line) had its setup refused behind `forge-wiring` since slice H. Its
setup is now **removed**, not refused:

- **Core:** `forge::gitlabaccess` keeps only what recognises and takes away what an older build
  set up (`key_of`, `hosts`, `held`, `without_lines`, `remove`). `set_up`, `with_lines`,
  `lines_shown`, `token_ok` and `host_in_project` are gone.
- **Window:** the `gitlab_access_lines` and `gitlab_access_set` commands are gone, and with them
  the list's persona names that only the setup's boxes read. Settings › GitLab access still lists
  each GitLab host and removes a token set up before, on the person's press.
- **Command line:** `purlis gitlab access` lists, and `purlis gitlab access <host> --remove`
  removes. Its `--persona`, `--stdin` and `--from-file` are gone; a host named without `--remove`
  answers with the sign-in sentence and changes nothing.
- **The `glab` guard** says one thing in every build: sign in under Settings › Accounts. The
  sentences that named the setup flow (`gitlab_flow`, and the "allow it in Settings › GitLab
  access" one) are gone, and so is the start note's GitLab clause that named it in a build without
  `forge-wiring`.

## Why removed, and not confined to a token connection

Critique 8 (c3) allowed either. Nothing of D9 uses this route: a token connection is read from the
process environment by the credential sources (`forge::credential`), never from a persona's vault
or a `glab` tool line. So there was nothing for a token connection to keep, and the setup was dead
code behind a refusal.

## What stays

- The removal paths, and `replaced.rs`'s recognition of old lines and of `gitlab-token-…` vault
  items, which are refused to a chat. A person with a token set up before removes it in the window
  or at their own terminal; nothing is deleted for them.
- What a chat holds is unchanged and now has a test of its own:
  `a_gitlab_chat_has_no_token_and_no_glab_login_of_the_persons` (from #7205's probe) composes each
  harness's chat from an app whose environment and home hold the person's GitLab token and `glab`
  login, and finds no token in the chat's environment and no login in `glab auth status`.
