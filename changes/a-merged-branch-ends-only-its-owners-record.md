### Security

- **A branch a merge deleted ends only its own chat's record.** When a chat's route sees one of
  its branches gone from the forge, it now ends that chat's record of the branch and no other.
  Before, if a merge deleted the branch and another chat made the name again through the route,
  the first chat's route could still erase the second chat's ownership, using what it had read
  while the name was gone (#7848).
