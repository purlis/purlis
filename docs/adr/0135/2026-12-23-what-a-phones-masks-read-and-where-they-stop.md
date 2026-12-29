# What a phone's masks read, and where they stop, 2026-12-23

Amends [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2, for the
texts a client reads by id (#10294 and the change after it).

- **A text is masked as it reads decoded too.** A vault value or a token spelled in
  percent-encoding, as a form writes it, or in HTML's character references is masked where it
  stands. Nothing is ever shown decoded.
- **A private key is masked whole**, from its first line to its last, a line at a time, so every line
  after it keeps its place. With one of the two cut off it is masked to that end of the text. The
  formats are PEM, OpenSSH, PGP, SSH2, OpenVPN and PuTTY.
- **The work has bounds**: four decodings of one character, one inside another, and 2 MiB of decoded
  text. Past either, purlis cannot say what the text spells, so the whole of it is masked: a text of
  one line is shown as `***`, and of a longer one nothing is shown and the client says to open it on
  the computer.
- **A read of changes has one time limit**, 10 seconds, and it holds inside a file as well as between
  two. Past it the answer is *too large*.
