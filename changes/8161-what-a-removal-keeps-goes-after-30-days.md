### Changed

- **What purlis keeps of a removed folder goes after 30 days.** The hidden refs that hold a removed
  branch's commits, and the records of the removal, used to stay for ever. They now go once a day
  while the project is open. The first time is about two days after you start this version, since
  purlis first makes sure this computer's clock can be trusted. A removal purlis set aside keeps its
  record, and its commits, for as long as its folder is there, or may be: on a disk that is not
  connected now, for example (#8161).
