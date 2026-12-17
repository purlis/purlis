### Security

- **A vault value is wiped from memory once purlis is done with it.** Every provider read, the
  vault file or 1Password item it came from, the output of the program that printed it, and what
  `secret set` reads to store are now overwritten as they are let go of, on success and on every
  refusal (#3770).
