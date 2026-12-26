# What each phone preset may decide, 2026-12-26

Amends [ADR 0134](../0134-a-project-has-one-home-and-every-client-attaches-to-it.md) §3, which gave
every phone one short list. **Ruled by the operator on 2026-12-26** (#10605, Q9). It is accepted
when the pull request that adds it is merged. Nothing here changes code.

**Why:** with a home on a server ([ADR 0142](../0142-a-home-can-run-on-a-server.md)) the phone may be
the only device at hand, so one fixed list is too narrow for some people and too wide for others.

## The decision

**Each phone has one of three presets: Read and answer, Standard or Full. The home keeps it and
refuses whatever is outside it.** A new phone starts at Read and answer. Each preset has all of the
one before it. What no row names is a full device's alone.

| Preset | What it may do |
|---|---|
| **Read and answer** | read chats, asks and what the phone shows today; reply and send a message; deny; Don't merge; stop a chat or task |
| **Standard** | allow once: a permission, a dispatch, a sandbox block, a site, and a vault use, run or login |
| | start, restart, hibernate and close chats |
| | carry on past a limit, for that chat and until the next window only |
| | renew a harness or forge sign-in the home already has |
| | read files, status, diffs and search, read-only |
| **Full** | Always and Never at the chat's own scope; undo a rule; end a cool-off; dispatch grants |
| | merge, bound to the head commit shown on the phone's own screen: a changed head voids it |
| | push to a branch that is neither the default branch nor protected |
| | open a project the home hasn't opened; apply a proposal; change a setting or a limit |
| | remove something: one exact target, shown with its hash on the native screen, never in a batch |
| | type a secret in: writing only, and the screen says *replace* where one exists |
| | sign in a harness or forge account the home already knows |

- **A full device may do all of this at once.** No client ever reads a secret's value back.
- **Marking as seen and snoozing stay with every preset**, as ADR 0134 §3 has them.
- **Stop all** can be pressed by a phone at any preset. Only the device that pressed it, or a full
  device, re-arms.
- **Unlocking a server home** is for Standard and Full (#10605, Q6).

### Root actions

These change who holds power, or can't be taken back:

- add or remove a device (a phone still removes itself at once, ADR 0136 §8); raise a preset; pair
  or remove a pool;
- accept the policy, a profile or an extension; turn a sandbox off;
- Always, or a grant, wider than the chat (persona or project scope);
- sign in a new account; a stable release.

**From a phone, at any preset, a root action waits.** Every device is told. Another full device may
confirm it at once, and any device may cancel it. It takes effect **1 hour** after a full device has
shown the notice, and after **24 hours** at the latest. The phone's preset is checked again then, and a
phone frozen, removed or lowered meanwhile takes its waiting actions with it. Full does not skip
the wait.

**Merge is not one**, because a wait would block everyday work. **A stable release is one**, because
releases are the person's word.

### Limits on every phone

- **No Face ID, no signature.** While Face ID is locked out or not set up, the phone falls to Read
  and answer, and only to the part that needs no signature: read, deny, Don't merge, stop. A reply
  or a message is signed, so it waits for Face ID too. The passcode never stands in.
- **A grant made from a phone lasts 24 hours**, Always and Never included, unless a full device
  confirms it. After that the chat asks again.
- **At most 30 big actions a day for each phone.** A big action is one of Full's rows or a request
  for a root action. Past 30, the phone is at Read and answer until midnight by the home's clock.
- **A chat that asks too often is paused for the phone**, and goes on asking on a full device.
- **Any device may freeze a phone**, at once and with no Face ID. A full device unfreezes it.

The three presets, the waits, the 24 hours and the 30 are fixed, not settings, so a phone at Full
can't loosen them.

## Decided in writing this, to be confirmed

- **D-10605-6. The cap is 30.** The ruling left the number to this record. It should never stop a
  heavy day of merges from a phone, about two an hour while awake, and should stop a stolen or
  tricked phone in minutes. Allow once is not counted: a busy chat asks for dozens.
- **D-10605-7. The wait is 1 hour once seen, and 24 hours at most**, from the starting values the
  operator agreed.
- **D-10605-8. A phone paired before presets keeps today's rights** until a full device gives it a
  preset. No phone gains or loses anything unasked.

## Consequences

- A phone at Read and answer can ask to raise its own preset, and gets it after the wait if nobody
  cancels. The notice on every other device is what protects the person.
- With one phone and no other device, a root action always takes 24 hours, and nobody else can
  cancel it.
- Today's phones may allow once and start a chat. A new phone gets those with Standard.
- ADR 0135's closed list of actions (§4) and its *only one-time choices* (§5) grow with the presets,
  in the changes that build them.
- The presets need a list of every device's keys in the home first. The Face-ID-only key is an
  amendment of ADR 0136, apart from this one.

## Rejected

- **One fixed list for every phone.** Too little for a person with no laptop on, too much for a
  phone that only reads.
- **No limits, with Face ID alone.** One tricked press could hand over the home, with no time to
  notice.
- **A weaker key for everyday actions.** An Allow can run a command, so it needs the same proof.
- **Full skips the wait.** The wait is for the case where the phone is in the wrong hands, and those
  hands would hold Full.
- **Lasting grants from a phone, kept for good.** They pile up unread. A full device shows them
  whole.
