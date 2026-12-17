### Security

- **A chat's network rules are stricter about this machine's own addresses.** A chat without the
  full sandbox is denied loopback in every address form, and where purlis cannot read this
  machine's addresses, its proxy carries only the local ports the chat was given. On macOS such
  a chat no longer connects over IPv6 directly: IPv6 hosts are reached through its proxy, and
  IPv4 works as before. A Java program that connects directly needs
  `JAVA_TOOL_OPTIONS=-Djava.net.preferIPv4Stack=true`.
