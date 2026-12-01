### Security

- **The Noise handshake on a host link uses snow 0.10.3.** It fixes RUSTSEC-2026-0626
  (GHSA-hxgq-9wwm-g797): in snow 0.10.0, when a handshake message failed, its rollback did not
  restore the cipher state. Tampered, unauthenticated input could stop a handshake, and a
  protocol that retried encryption could leak part of a sealed public key.
