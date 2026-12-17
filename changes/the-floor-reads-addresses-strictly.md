### Security

- **A chat's network rules at the floor are stricter about this machine's own services.** On macOS
  a chat without the full sandbox reaches IPv6 hosts through its proxy and no longer connects to
  them directly; direct IPv4 to other machines works as before. purlis now starts such a chat, and
  each command it runs with a credential, with `-Djava.net.preferIPv4Stack=true` in
  `JAVA_TOOL_OPTIONS` and with `DOTNET_SYSTEM_NET_DISABLEIPV6=1`, so Java and .NET programs connect
  over IPv4. In a chat, a value you set yourself is kept.
- **A chat says when purlis could not read this machine's network addresses.** It raises a Notice
  with what to do, and names the hosts listed as an address that the chat was not given.
