### Fixed

- **Clearing a deleted branch folder clears that one only.** Where another folder of the same name
  lay deeper in the workspace, git's record of that one could go instead. A folder put back while
  purlis clears its record is now left as it is (#10556).
