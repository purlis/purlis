# Amendment, 2026-12-17: a paired phone is woken by a content-free push through a service purlis runs (#9767)

Status: **accepted** (2026-12-19) by the operator. It is the change to this record that
[`docs/phone-inbox.md`](../../phone-inbox.md) (*Notifications*) and
[ADR 0134](../0134-a-project-has-one-home-and-every-client-attaches-to-it.md) ask for before
#9767 is built. [ADR 0078 is amended the same day](../0078/2026-12-17-a-phones-wake-up-goes-beside-the-link-never-on-it.md)
for the link's side of it.

§9 says what a run without an account sends to a host purlis runs: the signed updater's reads,
the static signed files beside them, and a report the operator sends (V64). This adds one more.

- **A wake-up to a paired phone.** Apple delivers a notification to an iPhone app only when the
  app's own provider sends it, and that provider's key cannot ship inside every copy of purlis.
  So a small service purlis runs passes the home's wake-up on to Apple's push service, and does
  nothing else.
- **Nothing is sent until a phone is paired** (ADR 0136), and nothing once the last phone is
  removed. A home with no phone, or whose phones have not turned notifications on, never contacts
  the service. A runner never does: it has no phones (ADR 0134 §1).
- **The wake-up carries no chat text.** It holds the phone's ticket (below), which carries the push
  token Apple needs to deliver it, and a fixed line such as *Something is waiting for you*. No project, chat,
  persona, ask, path or count. The phone then reads what to show from its home over its own link
  (ADR 0136 §3) and shows that in place of the fixed line. When it cannot reach its home, the
  fixed line is what it shows.
- **A wake-up needs the phone's ticket.** The paired phone gets a ticket from the service: its
  push token, encrypted so that only the service can read it, with an end date. The phone gives
  the ticket to its home and renews it. The service passes on a wake-up only for a ticket it
  issued that has not ended, and limits how often. It needs no account and stores no ticket.
- **The service keeps nothing.** No content, since none reaches it; no accounts; no stored
  messages. A token is held only while its wake-up is passed to Apple. A wake-up Apple cannot
  deliver is dropped, not queued.
- **When a wake-up is sent is ADR 0121's.** The home sends one where ADR 0121 would notify, for
  that phone, with that phone's quiet and snoozes (#9757). A phone whose link is open is told over
  the link and is sent none. A notification opens the question in the app and has no Allow or
  Deny of its own (ADR 0121, item 12).
- **It is listed in the network log** (X50), as a purlis line of its own, with its host and
  outcome and never the token. OB-15's no-account test stands for a home with no phone paired: it
  lists no purlis address but the updater's and the static files'.
- **It is off by default**, as every other send is: pairing a phone and allowing its
  notifications on the phone are the person's two acts that turn it on.

## What this costs

- Apple and the service see that a wake-up was sent to a phone, and when. Neither sees why.
- A notification on a phone that cannot reach its home says only that something waits.
- One more purlis address a home may contact. A wake-up that does not arrive costs only
  lateness: the phone shows what waits as soon as it reaches its home, and nothing waits on the
  push.

## What was rejected

- **The home sending to Apple itself.** It would need the provider's key in every copy of purlis.
- **The chat's text, or the ask, in the push.** Apple and the service would then hold it. The
  phone reads it from its home instead.
- **Sending through the service while no phone is paired**, or keeping a list of homes there.
  The service needs neither.
