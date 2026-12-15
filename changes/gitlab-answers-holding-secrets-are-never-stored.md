### Security

- **purlis no longer stores a GitLab answer that may hold a secret on disk.** The cache of the
  forge's answers that purlis keeps to make repeated reads cheap kept whole answers, among them
  a project's record, which older GitLab versions answer with its runners' registration token.
  Such a read now goes uncached, as do the instance's application settings and a runner's
  details. The forge lock's read of a project's CI/CD variables, whose answer holds each
  variable's value, is never stored or quoted either, even when it fails (#7214).
