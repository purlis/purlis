# ADR 0135 amended 2026-12-27: a phone's unlock is Face ID or Touch ID

[ADR 0136's amendment of 2026-12-26](../0136/2026-12-26-approvals-use-face-id-only.md) decides which
unlock a phone's approvals take. This is what it changes in [§5](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md).

- *A phone asks for its own unlock before an Allow, a start or a send* becomes: **a phone asks for
  Face ID or Touch ID before an Allow, a reply, a start or a send**, and never for the passcode in
  its place.
- **While neither can be used, the phone is reading only.** It shows all it shows today, and sends
  what §5 lets it send with no unlock: a Deny, a stop and a mark.
- **An action from a phone whose key the home does not hold comes to *no approval key***, with the
  home's reason, and nothing is done (client protocol 1.10).
