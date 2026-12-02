### Fixed

- **A chat reads more of its own repo through the forge route.** A compare whose branch has a `/`
  in its name, a commit search scoped to the repo with `repo:`, and why a pull request left the
  merge queue (its timeline's merge-queue events, through GraphQL) are answered. A GraphQL field
  purlis does not carry is now refused as not carried, no longer as "another repo", and its
  refusal says what to do. An argument or input key given twice in a GraphQL document is refused
  (#8569, #8618, #8619, #8621, #8622, #8624).
