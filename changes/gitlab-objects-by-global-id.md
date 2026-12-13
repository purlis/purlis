### Changed

- **A GitLab chat can name its project's objects by global id.** The forge route now asks GitLab
  which project a merge request, issue, note or milestone is in, so `glab` and a chat's own
  GraphQL can comment on a merge request or issue, edit a note, set a milestone, and read one of
  these objects by its `gid://gitlab/…` id. Each is carried only when GitLab places the object in
  one of the chat's projects. An object of another project, one GitLab does not know, and a
  GitLab that does not answer are refused, as before. A merge request also opens from a branch
  you pushed for the chat into one of its branch folders, as on GitHub. A discussion named by
  its GraphQL id is still refused: GitLab has no read that says which project it is in. Resolve a
  thread through the REST discussion routes instead.
