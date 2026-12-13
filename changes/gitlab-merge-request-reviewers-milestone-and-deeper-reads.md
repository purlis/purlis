### Added

- **A chat on a GitLab project can add reviewers and set a milestone on its merge requests by
  GraphQL.** The forge route now carries `mergeRequestSetReviewers` and
  `mergeRequestSetMilestone` on a merge request of the chat's own project. Reviewers are named by
  username and only added (`operationMode: APPEND`), as a chat on GitHub only requests reviewers:
  replacing or removing reviewers is still refused. The milestone must be one of the same
  project's; a group's milestone or another project's is refused, and clearing it is carried. A
  merge request of another project is refused.
- **A chat can read its GitLab project's merge trains, jobs and where a diff note is.** GraphQL
  reads of the project now reach its merge trains and their cars, its CI jobs, and a note's
  position in the diff, as a chat on GitHub reads the merge queue, check runs and review threads.
  Nothing they reach leads to another project.
