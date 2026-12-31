### Changed

- **kubectl and the program your kubeconfig signs in with are checked before their first run**
  (#11088). In Pool setup, as a cluster pool is added and before each link to its runner, purlis
  checks every link, the file itself and every folder on the way to it: each belongs to you or the
  system, and nobody else can write it. On a Mac the admin group may, as with Homebrew. A refusal
  names the folder or file and the command that puts it right.
