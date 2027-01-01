### Security

- **The comment a chat's vouch posts is screened more tightly.** A summary is refused when it opens
  with a slash command, holds an absolute path, or names a workspace's folder or a home folder in
  any letter case. A bot's word is refused with punctuation round it too. A chat whose title can't
  be posted is named by its id instead (#10872).
