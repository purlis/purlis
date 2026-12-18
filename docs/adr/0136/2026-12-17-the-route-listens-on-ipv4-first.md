# The route listens on IPv4 first, 2026-12-17

Amends [ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
§5, for #9759: what the first version of the route does, and what it leaves.

- **A network is chosen by its IPv4 range, and the route listens on this computer's IPv4 addresses
  there.** A home or office network has one. An IPv6 address is temporary on most systems, so a
  phone could not pin it. A network with IPv6 alone is not offered yet.
- **A chat is refused the route over IPv6 all the same**, and so is a connection from this machine.
- **Where the system has no Bonjour responder, the route still listens.** The phone then has only
  the address it pinned.
- **A network that is gone is looked for every five seconds.** The listener is closed as soon as
  that look finds the computer elsewhere, and opens again by itself once it is back.
