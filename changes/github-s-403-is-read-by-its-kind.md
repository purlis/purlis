### Fixed

- **A GitHub rate limit or single sign-on refusal is no longer read as "not an admin".** When
  GitHub refused to show a branch's protection for one of those reasons, purlis went on to judge
  the branch by a weaker sign. It now says the read failed, and why (#10421).
