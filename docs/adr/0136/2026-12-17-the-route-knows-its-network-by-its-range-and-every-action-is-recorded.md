# The route knows its network by its range, and every action is recorded, 2026-12-17

Amends [ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
§3, §5 and §6, and its table of tests, for #9758, #9759 and #9760.

**The network (§5)**

- **A peer is let in by its address.** It must be in the chosen network's range, and come in on
  that network's interface. A peer whose address is in the range of another of this computer's own
  networks is refused, and so is every peer while this computer's networks cannot be read.
- **A router that does not answer ends no link.** A local network is its interface, its range and
  its router's hardware address, as §5 says. The router is asked for when an interface changes and
  after a sleep, and while it is unanswered it is asked again less and less often. A link ends for
  a router that is known to be another, never for one that is silent.
- **Turning the route off wins.** A pass that began while the route was on admits nothing, and
  opens nothing, once it is off.
- **The home advertises on the chosen network's interface alone.** macOS's responder takes the
  interface. Avahi's publishing commands take none, so on Linux nothing is advertised, and a phone
  there has the address it pinned. The advertiser ends with the host, however the host ends.
- **Places are kept for phones.** A few of the connections that may be open before a key is proved
  are kept for addresses a paired phone linked from, so others cannot fill them all. Only a
  handshake that fails counts against an address or a pairing code: not a phone that went away or
  was slow.

**The WebSocket (§3)**

- **An extension a client offers is passed over.** The home's answer names none, and a message that
  uses one ends the connection.
- **An `Origin` that is the home itself is accepted**, where the home is asked by an IPv4 address
  or a `.local` name, as a phone's system may send it. Any other is refused, so a page's is.
- **A ping is answered**, and an answer nobody asked for is passed over.
- **The messages carry one stream of bytes.** A frame of the link may be split over several
  messages, or share one with the next, so each end joins what the messages carry before it reads a
  frame. Each message is still a whole one: a fragmented message ends the connection.

**The event log (§6)**

- **An action is recorded whatever it comes to.** One refused before it is worked on is
  `phone.refused`, with the phone its link proved and the class of the refusal, and nothing the
  phone said. At most ten refusals of a phone are written a minute, and the next says how many were
  not.
- **`phone.acted` says what was chosen** (allow, deny or stop), and `phone.removed` who removed it
  (the window, a terminal or the phone).
- **A pairing that paired no phone is `phone.not_paired`**, with why and how many connections did
  not know its code. It holds no code and no number.

**The tests**

- `this_machine_allows_no_route_on_loopback_or_on_every_address` is the name of the test the table
  calls `a_release_build_refuses_a_loopback_route`: it asks what a build without the test seam asks.
- `an_upgrade_from_the_home_itself_that_offers_an_extension_is_upgraded_without_it` and
  `an_upgrade_with_an_unknown_subprotocol_is_refused` take the place of
  `an_upgrade_with_an_extension_or_unknown_subprotocol_is_refused`.
