### Security

- **The forge route's socket door carries only the chat's GitHub hosts** (#7689). A request there
  for another forge's host, with its port said, is refused as a host the chat may not reach. A
  search term that names an organisation, a user or a repo after any punctuation, such as
  `#org:acme`, is refused as it would be without it.
