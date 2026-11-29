# Amendment 2026-11-29: Pool setup's identity step is Forge sign-in

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), the Migration
table's **Agent identity** row (the Pool setup step) and *What H built*'s "Runners and setup". The
steward's call of 2026-11-29 on #8244, for the person's review.

## What was wrong

H made Agent identity's setup refuse, and left Pool setup's step reading it. The step still read a
persona's forge tool line as "set up", still offered **Create the GitHub App**, which can only be
refused now, and said "your own sign-in never reaches a chat" while the refusal says chats use it.
Try it still proved the App by minting a token from its key in the vault.

## The decision

- **The step is Forge sign-in.** It is done once the person is signed in to the forge their repos
  are on: an account signed in on one of the hosts the project's clones have remotes on, read as
  Settings › Accounts reads it (`forge::accounts::list`, which asks the keychain whether each
  account's item is there). With no repo on a forge, any account signed in counts. Its one action
  signs in to that host in place, with the dialogs Settings opens; a host purlis knows no forge at
  says to declare it under Settings › Forges.
- **It keeps the id `identity`**, so a setup saved with the step skipped loads as skipped. Done was
  never stored: it is read each time.
- **Nothing of the old identity is read for it.** Not a persona's tool line, not an App's key or
  record, not a vault token. Try it no longer proves an App: its line for gh and git push says the
  step's state, and a chat started on the pool is what uses the sign-in.
- **The chat picker** marks a pool "Setup not finished" while no forge account is signed in on
  this machine, from the accounts file alone (no keychain read), unless the step was skipped there.
- **Agent identity's and GitLab access's tabs** offer no setup: no flow, no persona to tick, no
  token box. They list what was set up before and remove it, an App made and never finished too.
  The removal paths and `replaced.rs`'s recognition of the old vault items stay, as H built them.

## Not changed

The core's refused setup functions and their commands stay until the switch goes, as H said. A
build without `forge-wiring` is not shipped (H's residuals); its step reads the sign-in too.
