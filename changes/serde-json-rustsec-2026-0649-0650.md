### Security

- **JSON is read with serde_json 1.0.157.** It fixes RUSTSEC-2026-0649 and RUSTSEC-2026-0650: a
  crafted input could overflow the stack past the parser's nesting limit and crash the program
  reading it, and one kind of raw value could come out holding something other than a single
  valid JSON value.
