# Amended 2026-11-30: this user's alone on Windows is a SID and a DACL, through one audited module

*A mode bit is not an ACL*, above, left the Windows half of `0700` and `0600` uncosted. A
private DACL needs Win32 calls, and every one of them is an `unsafe fn` in the `windows` and
`windows-sys` crates. The workspace denies `unsafe`, and the standard library cannot read or
set a DACL. T5.2.a (#8278, map #7990) ports `purlis-same-user`, which every private
directory, credential and peer check rests on (FD-6), and it could not be done in safe code.

**The operator's ruling (D27.4, 2026-11-30, asked from #8278):** one sixth audited `unsafe`
module, Windows-only, in `purlis-same-user`. Third-party safe wrappers (`windows-acl`,
`windows-permissions`, `sysinfo`) were not taken: they would be unverified dependencies in
security-critical code. G1's NTFS ChangeTime call (D27.1, #8346) is its own ruling, and is
kept in the same module (below).

- **The module is `crates/same-user/src/win_ffi.rs`, declared `#[cfg(windows)]`.** Every
  call sits alone in a small safe function with a `// SAFETY:` comment saying what it upholds:
  buffer sizes, handle lifetimes, and `LocalFree` of what the system allocates. A failed call
  is an error, never a default, so each caller fails closed. A handle the system opens is an
  `OwnedHandle`, closed when dropped.
- **The calls, and only these:** `GetCurrentProcess`, `OpenProcess`, `OpenProcessToken` and
  `GetTokenInformation` (a token's user and default owner), `GetSecurityInfo` and
  `SetSecurityInfo` (a file's or directory's owner and DACL), `GetLengthSid`, `LocalFree`,
  `GetProcessTimes`, `CreateToolhelp32Snapshot`, `Process32FirstW` and `Process32NextW` (a
  process's parent and creation time), and `CloseHandle` through `OwnedHandle`. Also `GetFileInformationByHandleEx` with `FileBasicInfo`,
  for a file's NTFS `ChangeTime` (`purlis_same_user::change_time`): the one Windows call
  G1's ruling allowed for the Windows manifest identity (D27.1, #8346, R-112). It lives in this
  module, so the workspace's count of audited places stays at six and G1 calls the safe
  wrapper. The ruling also named `EqualSid`, `GetAce` and `GetNamedPipeClientProcessId`;
  none is used. The first two are not needed, and the third is no identity (under *What stays
  unix's*). A SID and an access list are compared and read as bytes copied out of these calls,
  in safe code (`windows.rs`), and each copy is checked against the SID's own length (its
  sub-authority count) or the list's (`AclSize`).
- **What "this user's alone" is on Windows:**
  - A user is a SID: this process's token's user. A SID that names nobody in particular (the
    null SID, Everyone, the creator placeholders, Anonymous) is unmapped, and is refused on
    either end.
  - A private directory or file is owned by this user, with a protected DACL whose one entry
    grants this user everything. `PrivateDirectory` sets this on a directory it made or found of
    this user's. A directory this call made itself, owned by its token's default owner (an
    elevated administrator's can be `BUILTIN\Administrators`), is made this user's. One that
    was there already, of anyone else's, is refused before anything changes. A directory just
    made has its parent's DACL until it is set, and access is checked only at an open, so its
    first open shares nothing: it is refused while any other handle holds it, then set private,
    then checked again on the handle that is held. Every file it
    writes is made with the same owner and DACL.
  - `read_private_file` reads only a file this user owns whose DACL lets nobody else in. A
    null DACL grants everyone and is refused. So is an allowed entry for any other SID,
    `SYSTEM` and `Administrators` included, and any kind of entry the check cannot read. A
    deny entry, an inherit-only entry and one that grants nothing are passed over.
  - A reparse point is opened as itself (`FILE_FLAG_OPEN_REPARSE_POINT`), and any component
    the check opens that carries `FILE_ATTRIBUTE_REPARSE_POINT` is refused, as above.
  - **Windows' `openat` is a handle that shares no delete** (#992). `PrivateDirectory` holds
    the handle its checks were made on, opened without `FILE_SHARE_DELETE`. While it is held,
    the directory can be neither renamed nor removed, so a name written under its path lands in
    the directory that was checked.
  - A file name it writes is one plain name Windows keeps as written. It has no separator,
    drive, stream (`:`), wildcard or control character, no trailing dot or space, and is no
    device name (`CON`, `NUL`, `COM1` and the rest, with any extension), per *Windows resolves
    names purlis believes are ordinary* above.
  - A name can also reach a file by its 8.3 short name (`CREDEN~1`), which is not checked. The
    names written are purlis's own, from code, not a peer's, so no other name is taken for one:
    a low risk.
  - Between a directory's creation and its first open sharing nothing, anyone the parent's
    inherited DACL gives `WRITE_DAC` could set its DACL and close again. The DACL is then set
    whole, so what they wrote does not last, and whoever can write DACLs under the parent
    already holds what the directory would guard: outside this record's threat model.
  - A process's parent comes from one Toolhelp snapshot, and is its parent only if it was
    created no later than the child. Windows keeps a parent's pid after the parent ends, so the
    number can be a newer process's.
- **What stays unix's for now:** who is at the other end of a socket or a pipe (`peer_of`,
  `peer_process_of`, `admit_host`, `socket_holder`, the `lsof` and `/proc` readings). On unix
  that is the kernel's word for the connection. A named pipe's client pid is only a number: it
  can be another process's by the time it is read, a remote client's is another machine's, and
  on the client end it is the caller's own. Its Windows form comes with the host's named pipe
  (T5.2b), with a ruling for the calls that read the connection's own token (impersonating the
  client), that tell a server end from a client end, and that refuse a remote client, rather
  than a weaker check under the same name;
  the session a process leads, which Windows has no counterpart of, so `session_of` refuses
  there and `inside_a_chat` vouches for no process; and the account's home and name.
- **The guard** is `crates/purlis-core/tests/it/six_unsafe_blocks.rs`, renamed from
  `five_unsafe_blocks.rs`. It allows the module whole by its one inner `allow`. It fails on a
  block without a `// SAFETY:` comment, on an `unsafe fn`, `impl`, `trait` or `extern` in it,
  on two blocks on one line, on a second allow, on the module declared without
  `#[cfg(windows)]` or reached any other way (`#[path]`, `include!`, a second `mod`), and on a
  block added or
  taken away without its count changing there. A seventh place is a new ruling.
- **Proof that the DACL bites** is asked of Windows' own tools on a real Windows, on each pull
  request that changes the crate, the workspace manifest or the workflow that runs it
  (`.github/workflows/same-user-windows.yml`, a pull request's alone and listed in
  `tools/ci-stages.mjs`'s `PR_ONLY`, ADR 0127): `whoami` for the SID,
  `Get-Acl` for the owner and the rules, `icacls` to open a file to others,
  `Get-CimInstance` for a parent. A second account on the runner, which this record asked for,
  is still not used. Granting another SID is what the check reads, and the kernel's enforcement
  of a DACL is Windows', not purlis's.
  With every guard switched off (#8393), the tests of the guards that switch removed were red.
  Three tests of a guard passed even so, and a test that passes with its guard taken away
  proves nothing: each of those three has a patch in
  `crates/same-user/mutants/` that takes its one guard away (the held handle, the length cap,
  the change time read), and the same workflow requires the test the patch names to fail.
