# Amendment, 2026-12-17: a phone's wake-up goes beside the link, never on it (#9767)

Status: **accepted** (2026-12-19) by the operator. It goes with
[ADR 0083's amendment of the same day](../0083/2026-12-17-a-paired-phone-is-woken-by-a-content-free-push.md),
which lets a home wake a paired phone through a service purlis runs.

The decision says *"Nothing on this path needs a server purlis runs."* That stays true.

- **The wake-up is not a connector and not a relay.** It carries no link frame and no key, and
  nothing reaches a home or a runner through it. A home still reaches a runner only by §2's
  connectors, and a phone still reaches its home only by its own link on the route (ADR 0136 §3).
- **The phone learns nothing from the wake-up but that it should look.** What waits, and every
  answer, cross only the phone's own link, both keys proved as §3 and ADR 0136 require. A lost,
  late or forged wake-up changes nothing the phone or the home decides.
- **The phone's wake-up ticket crosses its own link**, after pairing, and only when the person allows
  notifications on the phone. The ticket is the one ADR 0083's amendment describes; the
  home never holds the push token itself. It keeps the ticket in that phone's record (ADR 0136 §8, `phones.json`,
  Machine, device-bound) and in no other store. Removing the phone removes it, so a removed phone
  is never woken again. `docs/plane-format.md` gains the field in the change that writes it.
- **A runner sends no wake-up.** A runner never has phones (ADR 0134 §1). A runner chat's ask
  reaches the phone as it reaches the window: through the home that relays it (§4), and the home
  sends the wake-up.
- **A runner still holds one peer**, as ruled on
  [2026-10-15](2026-10-15-snow-and-the-windows-start-relayed-over-a-link.md) (item 3), where §3
  allowed one per device of the owner. A phone is no runner's peer (ADR 0136 §3), so pairing a
  phone or waking it adds none.
