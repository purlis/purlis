### Security

- **The comment a chat's vouch posts is read as a person would read it.** A summary is refused when
  it holds a path written with characters that only look like a slash, a percent-encoded path, a
  home folder's path without its first slash, or a path from a Windows variable. A merge bot's name
  is refused when a letter stands straight before it too (#11025).
