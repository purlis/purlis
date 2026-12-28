### Fixed

- **Devices says when it can't tell how much disk a pool holds.** *Disk held* said "0 B" where
  Docker's answer had no list of volumes. It now says "not read", with why under the table. A runner
  Docker lists without a size is counted as "size not known", no longer as "not listed" (#3856).
- **What removing a pool in Devices left is said in Devices only**, no longer in Settings › Pools
  too (#3856).
