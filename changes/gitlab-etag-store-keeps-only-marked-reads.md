### Security

- **GitLab answers are kept on disk only where purlis knows they hold no secret.** The native
  transport's ETag store now keeps a GitLab read only when the code that makes it marks it
  keepable (merge requests, issues, pipelines, jobs, milestones, the sign-in's own record),
  so a new endpoint is never kept by default. A group's own record, which may hold its runners
  registration token, is never kept, and the store an earlier build left is removed when purlis
  next opens it (#9685).
