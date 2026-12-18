# Amended 2026-12-17: at the floor on macOS, IPv6 goes through the proxy

Ruled by the operator on 2026-12-17, on [the floor](2026-10-14-14-the-floor-is-the-default.md).

1. **No direct IPv6 to other machines at the floor on macOS.** This holds what purlis wraps itself
   there: a Codex or opencode chat, and each brokered run of any chat. A Claude Code chat's own
   commands run in Claude Code's sandbox, which this does not change. What is held reaches every
   IPv6 host through its proxy, and still connects to other machines directly over IPv4. This Mac
   it reaches on the ports of its proxy and the ports a person allowed, at `127.0.0.1` and at
   `::1`. On a network with IPv6 alone, a tool that ignores the proxy variables reaches no other
   machine at the floor.
2. **purlis sets what makes Java and .NET connect over IPv4.** Both open IPv6 sockets by default,
   for IPv4 hosts too. At the floor on macOS a Codex or opencode chat, and each brokered run,
   starts with `-Djava.net.preferIPv4Stack=true` in `JAVA_TOOL_OPTIONS` and with
   `DOTNET_SYSTEM_NET_DISABLEIPV6=1`. In a chat, purlis's Java option goes before a person's own,
   so theirs win, and a value they set for .NET stays. A brokered run has purlis's alone, since it
   starts without its chat's options. What these settings also do:
   - each Java process prints `Picked up JAVA_TOOL_OPTIONS: …` on standard error;
   - a Java server listens over IPv4 only;
   - a .NET program has no IPv6 at all, so it neither listens on nor connects to `::1`.
3. **Known limit: a client that dials IPv4 through an IPv6 socket.** Some do, some gRPC clients
   among them. At the floor on macOS such a client reaches no other machine, and not the chat's
   proxy either, which listens at `127.0.0.1` alone. It needs a setting of its own that makes it
   open IPv4 sockets, or a chat the person starts without the sandbox. A program that tries an
   IPv4 socket after an IPv6 one needs nothing.
4. **Linux keeps direct IPv6.** purlis's supervisor makes each connection there and judges its
   address itself. A port given to a chat is given on the loopback interface.
5. **A connection is judged against this machine's address list.** The proxy, a brokered run's
   tunnels and the Linux supervisor need the list before they carry a connection to any address but
   a given port of loopback, and so does a host given as an address before a chat is granted it.
   The supervisor keeps a list for two seconds, and only to recognise an address in it: for any
   other address it reads the list again before it takes the address for another machine's. Where
   the system does not give the list, the chat says so, with what to do, and says it again where
   the list was read and then went unread.
