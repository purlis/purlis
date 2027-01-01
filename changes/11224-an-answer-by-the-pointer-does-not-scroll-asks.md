### Fixed

- **An answer by the pointer no longer scrolls Asks back to its top.** In a list scrolled down,
  answering an ask with the pointer took the list to its first row, and another ask's answer could
  come under the pointer. Now the list stays where it is; after an answer by a key, the row with
  the keyboard is still brought into sight (#11224).
