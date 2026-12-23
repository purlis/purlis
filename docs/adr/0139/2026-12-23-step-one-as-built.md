# Step one as built, 2026-12-23

Amends
[ADR 0139](../0139-a-conversation-is-one-channel-any-client-draws-and-a-phone-sees-a-chats-terminal-as-masked-text.md)
§2, for #9918. The record left these choices open. This says what step one does about each.

## What is searched

- **A piece of a value is 8 bytes.** Each value of 8 bytes or more has a digest of each run of 8 of
  its bytes, as it is written and with its line ends and edges taken out. A shorter value is
  known only whole.
- **A run of 8 identical bytes is no piece.** It would match a rule, a bar or a gap that any
  program draws.
- **The personal-data rules are not in the second search.** That search joins rows, and the end of
  one row beside the start of the next would read as a number or an address nobody wrote. The first
  search, of the lines as they stand, has them.
- **A credential's shape is also looked for from the start of each row**, over 4 KiB of the rows
  joined, and up to the end of each of the next 16 rows, and of the rows after those for as long as
  they hold nothing but what a credential is written in. A shape is known by where it begins, and
  for some by where it ends, so the words in the rows around it are not read as part of it.
- **What stands beside a wrapped credential is not read as part of it.** A box's character between
  two words is a blank. `*`, `#` and `:` at a row's edge are passed over. And each word is read on
  into the word under it, in the same column or the same cell of a table.
- **A JSON web token is masked on a screen**, and a wrapped one means nothing is shown. The masks of
  a text have no rule for it.
- **A private key is known by its first line and its last.** Either on the screen means nothing of
  the screen is shown. So does a first line in the 50 rows read above the screen with no last line
  after it, because the lines between have no shape of their own. In a page of history, either one
  in the rows read means the page is not shown. One pattern finds these lines in a text and on a
  screen, SSH2's form with the others, and a screen has PuTTY's lines too.
- **A key's body is known without either line.** Three lines or more together of 60 to 76
  characters of base64, each as long as the others, the last of them shorter or not, mean nothing
  is shown: a pager one page down, a part of a file, a hunk of a diff. A border, a diff's marker or
  a line's number beside them is passed over, and a line broken over up to four rows is read as
  one. Digests in hex, paths and one long line of base64 are not taken for one. A certificate's
  body is. One or two lines of a key alone are not found.

## What is sent

- **A value learned while a phone watches brings one more screen**, at once, outside the pace of
  two a second. It is sent even where the text did not move: `learned` in `Shown` counts the
  values learned since the watch began.
- **Where `learned` moves, the phone clears the earlier lines it read before**, and does not draw
  an answer to a read it made before. The person asks for them again.
- **A screen or a page of history is masked again where a value was learned as it was masked**,
  five times at most. After that it is not shown.
- **History is counted back from the screen.** A page says how many rows are newer than it. Output
  between two reads moves the rows, so two pages can share a row or miss one.
- **The 64 KiB limit is on the screen, and on each page of history.** It is not on both together.

## What holds a watch to its bounds

- **A phone looks at most at 30 screens a minute**, over all its links, each watch and each page of
  history counted. Past that a watch is told to open the screen on the computer and a read is
  refused, no window is asked and nothing is recorded. The page has *Try again*.
- **A window that has sent nothing for 5 seconds asks whether the phone still watches**
  (`Unchanged`, session protocol 1.124). The host answers and sends the phone nothing. The word
  that a watch ended can be lost where a link is behind, and a quiet terminal would not find out
  otherwise.
- **A window that has said nothing for 15 seconds shows the screen no more.** The host ends the
  watch and tells the phone to open the screen on the computer, so no old screen stands there as if
  it were followed. A window whose watch breaks off says so at once where it can.
- **The window's own emulator answers no program.** What it would answer is let go of as it is
  made.
