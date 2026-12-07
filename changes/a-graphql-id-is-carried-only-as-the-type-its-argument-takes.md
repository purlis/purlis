### Security

- **The forge route carries a GraphQL id only as the kind of object its argument takes.** It
  tied each id in a chat's mutation to the chat's own repos, but not to what the id was, so an
  issue or a milestone of the chat's own repo given as a `pullRequestId` was let through. The
  route now reads the object's type in the same lookup that places it, and refuses an id of
  another type, even one from the chat's own repo (#9100).
