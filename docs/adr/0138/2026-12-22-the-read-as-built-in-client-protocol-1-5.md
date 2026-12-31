# The read as built, in client protocol 1.5, 2026-12-22

Amends [ADR 0138](../0138-a-phones-conversation-is-built-from-what-purlis-hears-never-from-a-transcript.md),
for #10104: what the sketch under *Protocol 1.5, sketched* became, and what it left open.

- **An entry's turn is a number, counted by the window from 1 in the run**, not the turn a
  message names. The home names a turn by its own count and epoch, and the two counts are not the
  same thing, so a client groups entries by it and never sends it back.
- **An entry changes in place and keeps its id**: a message is delivered, an ask or a task ends.
  A read `after` an entry returns only newer entries, so a client that shows such an entry reads its
  page again to see how it ended.
- **A read `after` returns the oldest entries past the one named**, so a client that follows
  reads on until a page has none, and misses nothing the home still holds. `earlier` is the id of a
  page's first entry, where the home holds older ones.
- **64 KiB counts the entries' text**, as the record's own bounds do. A page is taken whole
  entries at a time.
- **The page is taken while the ledger is held and masked after it is let go of**, and only that
  page is. An entry that was cut is judged after it is masked, so a value remembered meanwhile
  withholds it.
- **A run purlis heard nothing of is answered "open it on your computer"**, never an empty
  conversation, which would say the chat did nothing.
- **A client leaves out an entry it cannot read**, of a kind or with a word a later home has, and
  shows the rest.
- **A home before 1.5 is never sent the read**: it could not read the frame and would end the
  link. A client before 1.5 that asks is refused, and is never sent an entry.
- **The host asks only a window of session protocol 1.123 or later.** Where the project's
  windows are all older, the phone is told to open the conversation on the computer.

**An entry says what was heard and nothing of how a harness shows it.** The window may draw a
conversation of its own from the same entries later; nothing in them belongs to the phone.
