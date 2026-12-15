### Security

- **No GitLab project record is kept on disk.** Every read of a GitLab project or a listing of
  projects, which may hold its runners registration token for a Maintainer, now skips the
  native transport's ETag store, and the store an earlier build left is removed when purlis
  next opens it (#9674).
