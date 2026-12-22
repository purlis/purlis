### Fixed

- **A link inside Markdown's emphasis links in a pane.** `_chat 641_`, `__#7819__`,
  `_PRs 7949 and 7969_` and `chats **125**, **719**` now link, each over the words inside and
  never the markers, as `**chat 641**` already did. `snake_case_7` and `foo_#12` still link
  nothing (#10172).
