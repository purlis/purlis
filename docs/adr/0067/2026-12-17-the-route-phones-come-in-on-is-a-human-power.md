# The route phones come in on is a human power, 2026-12-17

Amends ADR 0067 §5, class 3, for #9759, as
[ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
§7 decides.

- **No chat, agent browser or extension is carried to the route.** purlis's own proxies refuse the
  route's port on every address of this machine, in IPv4, in IPv6 and inside an IPv6 address, by
  address or by a name that resolves to one, whatever host, range or preset the chat was allowed.
  They refuse it whether the route is on or off, at the port it is set to and at the port it
  starts with.
- **The port is purlis's own.** No chat is allowed it as a service on this machine, and the route
  does not listen on a port a running chat was allowed: the window says so, and offers another.
- **A chat neither reads nor writes `route.json`**, as it does not `phones.json`.
- **The host refuses a connection from any address of its own machine as well**, unread, so the
  rule does not rest on the sandbox alone.
