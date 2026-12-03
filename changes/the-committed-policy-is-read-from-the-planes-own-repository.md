### Security

- **The committed policy is read only from the plane's own repository, and a "no commit" git
  is talked into never drops it.** A `.git` that names a git directory kept beside the plane, or
  links to one, now reads as strict instead of as that repository's policy, and so does a
  `.git` folder whose `commondir` points somewhere other than its own clone. And where git says
  the plane has no commit yet, purlis believes it only once the git directory's own files say
  so: an object format or ref storage added to `.git/config` no longer makes a project with a
  stricter committed policy run the default (#8634, #8635, #8388).
