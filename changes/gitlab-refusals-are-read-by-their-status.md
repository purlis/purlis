### Security

- **A GitLab failure that quotes another refusal is read as a failure.** Through `glab`, purlis
  reads the status `glab` says last, so a server error whose message mentions a 404 no longer
  reads as a branch, a pipeline file, a group or a project that is not there, and a push is
  refused instead of let through. The lock also refuses to read a protected branch rule that
  lets in someone by a kind of grant purlis does not know, such as a custom role (#10232).
