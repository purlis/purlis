### Fixed

- **A sandboxed chat on Linux writes files many times faster.** Every file a program made, changed,
  moved or removed was held against every rule of the chat's sandbox, 20 to 45 ms each, so `npm ci` and
  a first Rust build took very long, on a runner above all. Only the rules that could apply are read
  now, and what is allowed and refused is the same (#10414).
- **`tar` unpacks archives in a sandboxed chat on Linux again.** On a system as new as Ubuntu 26.04,
  the runner image's, it failed with "Cannot open: Function not implemented" (#10408).
