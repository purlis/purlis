# A phone has a link of its own, in a WebSocket, 2026-12-17

Amends ADR 0078 §3 and §4, for #9759, as
[ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
decides.

- **§3 keeps its link between hosts as it is.** A phone's link is another: the same suite and the
  same `snow`, with the pattern `XK`, since a phone holds its home's key before it dials, and
  `XKpsk0` for the one link it is paired over. It has a version and a magic of its own, and its
  handshake binds what it is for, so a runner's link, a phone's and a pairing never complete as
  one another.
- **§4's home listens, and for phones alone.** A home dials its runners and is dialled by none.
  It now listens for its paired phones too, on the one network the person chose, and only while
  they have the route on and a phone is paired. A runner never does.
- **The link key a desktop has for its runners is the one its phones pin.** It is made as the
  first pool is added or as the route is first turned on, whichever comes first.
- **The WebSocket's frames are `tungstenite`'s**, with no TLS and no HTTP server: the host reads
  one small request and answers it.
