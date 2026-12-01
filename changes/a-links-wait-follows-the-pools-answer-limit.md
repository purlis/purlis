### Changed

- **Every wait for a runner's answer now follows the pool's "Longest wait for a runner's
  answer".** The link that lists a runner's chats, checks it, keeps a profile on it or runs a
  sign-in over it held to a fixed 20 seconds of its own. It now waits as long as that limit (30
  seconds unless you change it), so raising the limit in the pool's settings moves every one of
  these waits from the next link.
