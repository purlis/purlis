### Security

- **Every reader of a GraphQL request refuses a key given twice.** The forge route already
  refused a document that gives an argument or an input key twice. The readers that decide
  whether a merge is pinned to its head, and which pull request it merges, now refuse it too, and
  so does a key given twice in the request's JSON (a variable, a key of an input object a variable
  holds, or the document itself). So the route never acts on one value while the forge acts on
  another (#8418).

### Fixed

- **A merge refusal suggests quoting a field only when that would work.** For a `gh api` call
  whose field value the shell fills in, the refusal used to suggest the quoted form (`-f
  "sha=$S"`) even on a merge path, or beside another unquoted field, where the quoted call is
  refused as well. It now suggests the quoted form only when the whole call would then pass, and
  otherwise asks for the value to be written out (#8418).
