### Fixed

- **Removing several branch folders of one repo at once no longer fails or keeps one at
  random.** A removal that read the clone while another was deleting its own folder kept its
  folder as unreadable, or failed on git's lock (#8967).
