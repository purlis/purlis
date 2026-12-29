### Changed

- **`optional = true` on a tool's only value is refused when the project file loads.** A run
  always hands at least one value, so the only one is never left out; the tool is left out with
  a sentence that says so.

### Security

- **`purlis secret set` from standard input keeps the value in one wiped buffer** from the read
  to the store, where before its last copy was a plain string.
