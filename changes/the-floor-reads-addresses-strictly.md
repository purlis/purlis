### Security

- **A chat's network rules at the floor are stricter about this machine's own services.** On macOS
  a Codex or opencode chat without the full sandbox, and each command any chat without it runs with
  a credential, reaches IPv6 hosts through its proxy and no longer connects to them directly;
  direct IPv4 to other machines works as before. purlis now starts both with
  `-Djava.net.preferIPv4Stack=true` in `JAVA_TOOL_OPTIONS` and with
  `DOTNET_SYSTEM_NET_DISABLEIPV6=1`, so Java and .NET programs connect over IPv4. In a chat, a
  value you set yourself is kept. With these, each Java process prints
  `Picked up JAVA_TOOL_OPTIONS` on standard error, a Java server listens over IPv4 only, and a
  .NET program cannot use `::1`. A known limit: a client that dials IPv4 through an IPv6 socket, as
  some gRPC clients do, reaches neither other machines nor the proxy there. It needs its own
  setting for IPv4 sockets, or a chat started without the sandbox.
- **A chat says when purlis could not read this machine's network addresses.** It raises a Notice
  with what to do, and names the hosts listed as an address that the chat was not given.
- **A refused connection to another of this machine's addresses, or directly over IPv6, no longer
  offers an Allow that would not help.** The Notice says how to connect instead.
