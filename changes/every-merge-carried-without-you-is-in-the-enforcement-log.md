### Changed

- **Every merge a chat makes without your press is in its enforcement log, before it is sent.**
  Until now `guards.merge = "log"` wrote the chat and the repo, and `off` wrote nothing. Both now
  also write the request's number and the commit. Where the log can't be written, or is full, the
  merge waits for your press (#10657).

### Fixed

- Settings › Project › Policy lists and counts the merges that went through without you. It left
  them out as lines purlis did not write (#10657).
