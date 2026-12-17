# Amended 2026-12-17: at the floor on macOS, IPv6 goes through the proxy

Ruled by the operator on 2026-12-17, on [the floor](2026-10-14-14-the-floor-is-the-default.md).

1. **No direct IPv6 at the floor on macOS.** A program in a chat at the floor opens no IPv6
   connection but to `::1`, on the ports of the chat's proxy and the ports of this Mac a person
   allowed. It reaches every IPv6 host through the proxy, and still connects to other machines
   directly over IPv4. The floor denies loopback in every address form.
2. **What a program that uses no proxy needs.** One that tries IPv4 after IPv6 needs nothing.
   One that opens only IPv6 sockets is told to use IPv4, or the proxy. Java opens IPv6 sockets
   by default, for IPv4 hosts too: start it with `-Djava.net.preferIPv4Stack=true`, for every Java
   program of a chat through `JAVA_TOOL_OPTIONS=-Djava.net.preferIPv4Stack=true`.
3. **Linux keeps direct IPv6.** purlis's supervisor makes each connection there and judges its
   address itself. A `localhost` rule that denies covers every address of the machine, in either
   form of an IPv4 one; one that allows a port gives it on the loopback interface alone.
4. **This machine's addresses are read strictly.** Where the system cannot list them, the proxy,
   a brokered run's tunnels and the Linux supervisor carry only a port of loopback the chat was
   given, and the proxy's refusal says why. A host given as an address is left out of what a chat
   is granted.
