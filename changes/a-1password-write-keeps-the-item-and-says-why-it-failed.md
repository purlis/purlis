### Fixed

- **Filling a secret in a 1Password vault keeps the rest of its item, and says why it could not.**
  purlis now sends the item back as 1Password gave it, with the one field changed, so an item you
  made by hand keeps its category, sections, other fields and tags. Before, purlis rebuilt it as a
  Password item. When 1Password refuses the write, the message shows what `op` said, with every
  value masked, and the ask stays open and says to type the value again.
