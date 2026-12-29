### Added

- **A runner clears an ended chat's build outputs by itself.** Once a chat on a runner is closed and
  its build outputs, such as `target/`, are unused for an hour, the runner clears them, with no
  desktop linked. When its disk is low it also clears those of idle chats, the longest unused first,
  until there is room again. The folder, its branch and uncommitted work stay, and on an SSH host
  only the copies purlis keeps there are looked at (#10748).
