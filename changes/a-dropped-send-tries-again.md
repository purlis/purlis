### Changed

- A send of code to a pool's runner that loses the link now waits for the link to come back and
  sends the same bundle again, up to the pool's "Most tries of a code send", all within "Longest
  code send". A send whose last byte had gone is checked against what the runner holds, never
  sent a second time.
