# Amended 2026-12-26: a window and its session host know each other's build

_Amends §2 (lifecycle), §3 (supervision) and §4 (the protocol's version). #10478, and #2310's
handshake check._

An update can leave a window beside a session host that another build started: a host kept as a
login item (FD-17, #655) serves on after a quit, and one whose window crashed serves on for the
grace period. Both are normal, so what holds then is decided here.

## Decided

1. **Each end says its build in the handshake.** A build is the version a release stamps
   (`PURLIS_RELEASE_VERSION`, a dev build's run included) and the commit it was built from. It is
   an optional `build` beside the versions in the hello, and beside the agreed version in the
   answer. A build from before the field ignores it, and is told apart by saying none. A `build`
   that does not read counts as none and never refuses a link.
2. **The protocol's version still decides what the two can do.** The build decides nothing the
   host may be asked. A window goes on with a host of another build with what the agreed version
   allows, as before.
3. **A window asks an idle host of another build to make way** (`stand_down`, session protocol
   1.128, the window's alone as `quit` is). The host decides and stops in one step, under the lock
   every start is listed by. It refuses `in_use` while it has a program (running, starting, or
   ended and not yet read by a window), a project held on any link, or a project still being saved,
   as a save cut short would be lost work. So no chat is ever ended by a mismatch. The window waits
   for that host's process to end, and then it, or its service manager, starts a host of its own
   build. That end does not count toward the breaker. A phone linked to that host links again.
4. **It asks at most once a launch, and never a host it started itself.** An older window beside a
   newer binary on disk would otherwise replace its host for ever. A host before 1.128 is never
   asked: it knows no way to refuse, and a `quit` would end its chats. A host that a person runs
   (`purlis serve`) refuses, as nothing would start it again.
5. **Otherwise the window goes on and says so**, in one Notice that can be dismissed, naming both
   versions, or "an older version" for a host that says none. No modal: nothing is lost, and
   nothing has to be done now.

Two builds are the same where version and commit are equal. A build made by hand knows no commit,
so two of one version read as the same.

## The files both write

What holds for each when two builds share it. "Drops" means that a build which rewrites the whole
file from its own types loses a field a later build added.

| File                                                                                                  | Held by                                                   | When two builds share it                                                                                                                                                         |
| ----------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `app/spool/keys.json`                                                                                 | `keys.json.lock`, then the folder's lock for older builds | Merged on write ([2026-12-25](2026-12-25-the-hook-spools-keys-are-locked-by-a-file-of-their-own.md)). Another version is refused and left alone. Drops an unknown field of a key |
| `app/spool/messages/<n>/`                                                                             | One file a message, made once and never written over      | Signed, with a version in each                                                                                                                                                   |
| `app/dispatches/<id>.json`                                                                            | A lock on the folder, then a replace                      | A record of another version reads as absent and is not rewritten. Drops                                                                                                          |
| `sandbox-grants/<key>.json`                                                                           | `sandbox-grants.lock`                                     | **No version.** Drops, and a shape the older build cannot read is set aside, keeping the vault grants alone                                                                      |
| `machine.json`                                                                                        | The machine lock                                          | Another version is refused and left alone. Drops. The host writes it only to make a missing device id                                                                            |
| The save's own files (`purlis-op.json`, `purlis-resolve.json`, `plane-push.json`, `save-branch.json`) | The save's claim, `purlis-save.lock`                      | One save at a time, whichever build runs it. `purlis-op.json` and `save-branch.json` drop                                                                                        |
| `save-journal.jsonl`                                                                                  | Nothing: read, then replaced                              | Lines are kept as text. Two saves ending at once can lose one line of history, of one build or two                                                                               |
| `forge-accounts.json`                                                                                 | The refresh lock                                          | Unknown fields kept                                                                                                                                                              |
| `forge-budget/<account>.json`                                                                         | A lock of its own                                         | Drops. It holds this hour's count alone                                                                                                                                          |
| The runner hours                                                                                      | A lock of its own                                         | Unknown fields kept                                                                                                                                                              |
| The link key, in the keyring                                                                          | `link-key.lock`                                           | Made once, then only read                                                                                                                                                        |
| `browser-logins/`                                                                                     | The keyring lock and one lock a store                     | Replaced whole                                                                                                                                                                   |
| `app-state/<clone key>/`                                                                              | `<clone key>.lock`                                        | Its id and owner are made once, and each chat's record is its own file                                                                                                           |
| `chat-settings/`, `skill-sets/`                                                                       | Named by a digest of the settings, or of the skills       | A build that writes something else writes another name                                                                                                                           |

The rest has one writer, whichever builds run. The event log has the host that holds
`events.lock`, so two builds never drain a spool at once. `purlisd`'s folder (its credentials,
host record, asks and kill switch) has the host that holds `purlisd.lock`. A window that finds the
host's lock held links to that host.

**So a field added to a file that drops must be one that can be lost**, or the change that adds it
also has that file keep what it does not know, as `forge-accounts.json` does. This matters most for
`sandbox-grants/<key>.json`, which has no version to refuse by.

## Rejected

- **A protocol minor for each build.** The version says what the ends can do, and two builds of
  one minor are common. It would not say which build a host is.
- **Asking for the build with a command.** A host that is too old answers with a refusal, after the
  link is in use. The hello is read before anything else.
- **The window asking whether the host is idle, then quitting it.** A chat can start in between,
  and the quit would end it (the race #6704's amendment names).
- **Replacing a host with chats in it.** A chat's program can be handed over on Linux alone (#10269).
- **Refusing the link of another build.** The chats in that host could then not be reached.
