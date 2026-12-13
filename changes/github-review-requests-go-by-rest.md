### Changed

- **A chat requests reviewers on GitHub through REST only.** Its forge route no longer carries
  GraphQL's review-request mutations: a chat is told to use
  `POST repos/OWNER/REPO/pulls/N/requested_reviewers`, which adds reviewers and never removes
  them.
