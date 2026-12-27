# What each phone preset may decide, 2026-12-26

Amends [ADR 0134](../0134-a-project-has-one-home-and-every-client-attaches-to-it.md) §3, which gave
every phone one short list. **Ruled by the operator on 2026-12-26** (#10605, Q9). It is accepted
when the pull request that adds it is merged. Nothing here changes code.

**Why:** with a home on a server ([ADR 0143](../0143-a-home-can-run-on-a-server.md)) the phone may be
the only device at hand, so one fixed list is too narrow for some people and too wide for others.

## The decision

**Each phone has one of three presets: Read and answer, Standard or Full. The home keeps it and
refuses whatever is outside it.** A new phone starts at Read and answer. Each preset has all of the
one before it. What no row names is a full device's alone.

- **The home reads the preset from its own phone record on every request**, and never takes it from
  the phone. It is kept in `phones.json`, beside that phone's keys.
- **A preset above Read and answer needs the Face-ID-only approval key** (#10616). A phone that is
  paired again starts at Read and answer.
- **A company's policy may cap the highest preset a phone can hold.** A phone above the cap is held
  to it from its next request.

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
- **Stop all** can be pressed by a phone at any preset, with no Face ID. Only the device that pressed
  it, or a full device, re-arms. Re-arming gives power back, so a phone signs it.
- **Unlocking a server home** is for Standard and Full (D-10605-16).
- **Renewing a sign-in keeps its account.** One of another account is dropped (ADR 0143, D-10605-14).

### Root actions

These change who holds power, or can't be taken back:

- add or remove a device (a phone still removes itself at once, ADR 0136 §8); pair or remove a pool;
- accept the policy, a profile or an extension; turn a sandbox off;
- Always, or a grant, wider than the chat (persona or project scope);
- sign in a new account; a stable release.

**From a phone, at any preset, a root action waits.**

- **Every device is told.** Another full device may confirm it at once. Any device may cancel it, at
  once and with no Face ID.
- **It takes effect 1 hour after the person opens the notice on a full device**, and after 24 hours
  at the latest. A notice drawn in a window nobody is at does not start the hour.
- **The phone is checked again then.** One frozen, removed or lowered meanwhile takes its waiting
  actions with it. Full does not skip the wait.
- **It is kept on disk**, through a restart and a reboot. None takes effect while the home is locked.
  One whose time passed meanwhile is told to every device again, and waits 1 hour from the unlock.

**Merge is not one**, because a wait would block everyday work. **A stable release is one**, because
releases are the person's word.

### Raising a preset

**A phone may ask for a higher preset, and it takes effect only when a full device confirms it.
Waiting alone never raises one** (ruled by the operator on 2026-12-26, after Q9).

- **Every device is told of the ask, and any device may cancel it.** It counts as one of the phone's
  3 root requests a day, and lapses after 24 hours with no answer.
- **The same holds for adding a full device from a phone.** Otherwise a phone could wait for a full
  device of its own, and confirm itself there. A phone added by waiting starts at Read and answer.
- **A person with no full device** pairs one first (ADR 0143, D-10605-10).

### Limits on every phone

- **No Face ID, no signature.** While Face ID is locked out or not set up, the phone falls to Read
  and answer, and only to the part that needs no signature: read, deny, Don't merge, stop. A reply
  or a message can't be sent until Face ID works. The passcode never stands in.
- **A message that waits in the home** (#10678) is Read and answer's, and is not handed over for a
  frozen phone.
- **A grant made from a phone lasts 24 hours**, Always and Never included, unless a full device
  confirms it. After that the chat asks again.
- **At most 30 big actions a day for each phone**, a big action being one of Full's rows. Past 30,
  the phone is at Read and answer until midnight by the home's clock, and asks for no root action.
- **At most 3 requests for a root action a day for each phone**, counted apart.
- **A chat that sends more than 10 asks in 10 minutes is paused for the phone** for an hour. Its asks
  still show on a full device.
- **Any device may freeze a phone**, at once and with no Face ID. A full device unfreezes it. A phone
  can't freeze a full device.
- **A frozen phone can still take power away**: cancel a waiting root action, freeze another phone,
  and press Stop all. It reads nothing, decides nothing else and re-arms nothing. So a stolen phone
  that freezes the person's own can't keep them from cancelling what it asks for.
- **Every device is told** when a phone is frozen or its preset changes, up or down.
- **The home logs each big action and each root action of a phone**, with its target and never a
  secret. Every full device can read the log.

The presets, the waits, the 24 hours and the counts are fixed, not settings, so no phone can loosen
them.

## Decided in writing this

Confirmed by the person on 2026-12-27.

- **D-10605-6. The caps are 30 big actions and 3 root requests.** The ruling left the number to this
  record. Thirty leaves room for a heavy day of merges, about two an hour while awake, and keeps one
  phone's day within what a person can review. Allow once is not counted: a busy chat asks for
  dozens. Root actions are rare, so three is plenty.
- **D-10605-7. The wait is 1 hour once opened, and 24 hours at most.** The ruling gave no number. An
  hour lets the person think again, and a day passes at least one time they look.
- **D-10605-8. A phone paired before presets keeps today's rights** until a full device gives it a
  preset. No phone gains or loses anything unasked.
- **D-10605-9. A chat is paused for the phone past 10 asks in 10 minutes, for an hour.** The ruling
  gave no number. A person can't read more than one a minute with care.
- **D-10605-16. Standard may unlock a server home.** The ruling says *a phone whose preset allows it*.
  Unlocking brings back what was running, and Standard may already start a chat.
- **D-10605-17. A new phone starts at Read and answer**, so a wider preset is always given on purpose.
- **D-10605-18. Only a full device unfreezes, and a frozen phone may still cancel, freeze and Stop
  all.** Any phone may freeze, so a phone that could unfreeze would undo it.

- **D-10605-19. Adding a full device from a phone needs a full device's confirmation too, and an ask
  for a higher preset lapses after 24 hours.** The first follows from the ruling on presets, and
  narrows Q9's *add a device*. The second keeps an old ask from being confirmed by mistake.

## Consequences

- With one phone and no other device, a root action always takes 24 hours, and the phone's preset
  can't be raised.
- Today's phones may allow once and start a chat. A new phone gets those with Standard.
- ADR 0135's closed list of actions (§4) and its *only one-time choices* (§5) grow with the presets,
  in the changes that build them.
- The presets need a list of every device's keys in the home first. The Face-ID-only key is an
  amendment of ADR 0136, apart from this one.

## Rejected

- **One fixed list for every phone.** Too little for a person with no laptop on, too much for a
  phone that only reads.
- **No limits, with Face ID alone.** A wait and a notice give the person time to think again.
- **A weaker key for everyday actions.** An Allow can run a command, so it needs the same proof.
- **Full skips the wait.** Who holds power at a home should always be seen on a second device first.
- **A preset raised by waiting.** A phone left alone for a day would then set its own limits.
- **Lasting grants from a phone, kept for good.** They pile up unread. A full device shows them
  whole.
