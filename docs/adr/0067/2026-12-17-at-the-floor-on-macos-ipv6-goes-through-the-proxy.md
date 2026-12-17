# Amended 2026-12-17: at the floor on macOS, IPv6 goes through the proxy

Ruled by the operator on 2026-12-17, on [the floor](2026-10-14-14-the-floor-is-the-default.md).

1. **No direct IPv6 to other machines at the floor on macOS.** A program in a chat at the floor
   reaches every IPv6 host through the chat's proxy, and still connects to other machines directly
   over IPv4. This Mac it reaches on the ports of the chat's proxy and the ports a person allowed.
   Such a port is given on `::1` and on this Mac's other local IPv6 addresses, such as a
   link-local one, as it is over IPv4. On a network with IPv6 alone, a tool that ignores the proxy
   variables reaches no other machine at the floor.
2. **purlis sets what makes Java and .NET connect over IPv4.** Both open IPv6 sockets by default,
   for IPv4 hosts too. At the floor on macOS a wrapped chat, and each brokered run, starts with
   `-Djava.net.preferIPv4Stack=true` in `JAVA_TOOL_OPTIONS` and with
   `DOTNET_SYSTEM_NET_DISABLEIPV6=1`. In a chat, purlis's Java option goes before a person's own,
   so theirs win, and a value they set for .NET stays. A brokered run has purlis's alone, since it
   starts without its chat's options. A program that tries IPv4 after IPv6 needs nothing; any
   other that opens only IPv6 sockets needs its own setting for IPv4.
3. **Linux keeps direct IPv6.** purlis's supervisor makes each connection there and judges its
   address itself. A port given to a chat is given on the loopback interface.
4. **A connection is judged against this machine's address list.** The proxy, a brokered run's
   tunnels and the Linux supervisor need the list before they carry a connection to any address but
   a given port of loopback, and so does a host given as an address before a chat is granted it.
   Where the system does not give the list, the chat says so, with what to do.
