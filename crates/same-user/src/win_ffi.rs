// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The workspace's sixth audited `unsafe` module: Windows' security and process calls**
//! (the operator's ruling D27.4, 2026-11-30, #8278; ADR 0031 as amended that day).
//!
//! Every Win32 call purlis-same-user makes on Windows is here, and nothing else is. Each sits
//! alone in a small safe function with a `SAFETY` comment, and hands back only what it copied
//! out: owned bytes, numbers, or an error. **A failed call is an error, never a default**, so
//! every caller fails closed. Handles the system opens for us are owned (`OwnedHandle`, closed
//! by `CloseHandle` when dropped), and memory the system allocates for us is freed by
//! `LocalFree` when its guard drops, on every path out.
//!
//! The calls, and nothing more: `GetCurrentProcess`, `OpenProcess`, `OpenProcessToken`,
//! `GetTokenInformation`, `GetSecurityInfo`, `SetSecurityInfo`, `GetLengthSid`, `LocalFree`,
//! `GetProcessTimes`, `CreateToolhelp32Snapshot`, `Process32FirstW`, `Process32NextW`, and
//! `CloseHandle` through `OwnedHandle`; and, for G1's
//! Windows manifest identity (D27.1, #8346), `GetFileInformationByHandleEx` with
//! `FileBasicInfo`, for a file's NTFS change time, kept here so one module holds them all. A SID and an access
//! list are compared and read as the bytes copied out of these, in safe code (`windows.rs`), so
//! `EqualSid` and `GetAce` are not needed. A named pipe's peer is not read here yet: the client's
//! pid (`GetNamedPipeClientProcessId`) names a process, not the connection, so it is no identity;
//! the host's port (T5.2b) asks for the calls that read the connection's own token.

#![allow(
    unsafe_code,
    reason = "the sixth audited module the operator allowed (D27.4, 2026-11-30); each block says why it is sound"
)]

use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_FILES, ERROR_SUCCESS, FILETIME, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetLengthSid, GetTokenInformation, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_INFORMATION_CLASS,
    TOKEN_QUERY, TokenOwner, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandleEx,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

/// The most a SID can be: revision, count, authority and 15 sub-authorities
/// (`SECURITY_MAX_SID_SIZE`).
pub(crate) const MOST_SID: usize = 68;

/// The most bytes a token's information is read into. A user or owner is a pointer and one SID,
/// under a hundred bytes; anything past this is not one.
const MOST_TOKEN_INFORMATION: u32 = 4096;

/// The most an access list can be: its size is a `u16`.
const MOST_ACL: usize = u16::MAX as usize;

/// The most processes one listing reads, far past any machine's.
const MOST_PROCESSES: usize = 1 << 20;

/// The SID of the user this process runs as: `TokenUser` of its own token.
pub(crate) fn this_process_user() -> io::Result<Vec<u8>> {
    token_sid(&this_process_token()?, TokenUser)
}

/// The SID this process's token makes the owner of what it creates: `TokenOwner`, which is the
/// user's SID or, for an elevated administrator on some machines, `BUILTIN\Administrators`.
pub(crate) fn this_process_default_owner() -> io::Result<Vec<u8>> {
    token_sid(&this_process_token()?, TokenOwner)
}

/// The SID of the user process `pid` runs as: `TokenUser` of its token.
pub(crate) fn process_user(pid: u32) -> io::Result<Vec<u8>> {
    let process = open_process(pid)?;
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `process` is a live handle this function owns, opened with
    // `PROCESS_QUERY_LIMITED_INFORMATION`, which is what `OpenProcessToken` needs, and it
    // outlives the call. `token` is a local the call writes one handle to, or leaves null.
    let opened = unsafe { OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &mut token) };
    if opened == 0 {
        return Err(io::Error::last_os_error());
    }
    token_sid(&owned(token)?, TokenUser)
}

/// When process `pid` was created: its `GetProcessTimes` creation time, in 100-nanosecond
/// ticks since 1601 (a `FILETIME`).
pub(crate) fn process_created(pid: u32) -> io::Result<u64> {
    let process = open_process(pid)?;
    let mut times = [FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    }; 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: `process` is a live handle this function owns, opened with
    // `PROCESS_QUERY_LIMITED_INFORMATION`, which `GetProcessTimes` needs. The four pointers are
    // to four distinct, initialised `FILETIME`s on this stack frame, each borrowed exclusively
    // for the call and written whole by it; nothing else is touched.
    let read = unsafe { GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    let ticks = u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime);
    if ticks == 0 {
        return Err(io::Error::other(format!(
            "process {pid} has no creation time"
        )));
    }
    Ok(ticks)
}

/// Every process on the machine now, as `(pid, parent pid)`: one Toolhelp snapshot, read whole.
/// A listing that fails part way is an error, never a shorter list.
pub(crate) fn processes() -> io::Result<Vec<(u32, u32)>> {
    // SAFETY: `CreateToolhelp32Snapshot` takes two numbers and returns a new handle or
    // `INVALID_HANDLE_VALUE`; it reads no memory of this process.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = owned(raw)?;
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).map_err(io::Error::other)?,
        ..PROCESSENTRY32W::default()
    };
    let mut listed = Vec::new();
    // SAFETY: `snapshot` is a live snapshot handle this function owns. `entry` is an
    // initialised `PROCESSENTRY32W` on this stack frame whose `dwSize` is its own size, as the
    // call requires, borrowed exclusively for the call, which writes at most that many bytes.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while more != 0 {
        listed.push((entry.th32ProcessID, entry.th32ParentProcessID));
        if listed.len() > MOST_PROCESSES {
            return Err(io::Error::other("the process listing does not end"));
        }
        // SAFETY: as for `Process32FirstW` above: the same live handle and the same entry,
        // whose `dwSize` the call left as it was.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    let why = io::Error::last_os_error();
    if why.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
        return Err(why);
    }
    Ok(listed)
}

/// When what `file` has open last changed, its data or its metadata: NTFS's `ChangeTime`, in
/// 100-nanosecond ticks since 1601, from `GetFileInformationByHandleEx` with `FileBasicInfo`
/// (G1's manifest identity, D27.1, #8346). `file` must have been opened with
/// `FILE_READ_ATTRIBUTES`. A file system that keeps no change time reports 0, which is an
/// error here, never a time.
pub(crate) fn change_time(file: BorrowedHandle<'_>) -> io::Result<u64> {
    let mut info = FILE_BASIC_INFO {
        CreationTime: 0,
        LastAccessTime: 0,
        LastWriteTime: 0,
        ChangeTime: 0,
        FileAttributes: 0,
    };
    let size = u32::try_from(size_of::<FILE_BASIC_INFO>()).map_err(io::Error::other)?;
    // SAFETY: `file` is open for the call's length (the caller lends it). `info` is an
    // initialised `FILE_BASIC_INFO` on this stack frame, borrowed exclusively for the call, and
    // `size` is exactly its size, the size `FileBasicInfo` asks for, so the call writes nothing
    // past it.
    let read = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&raw mut info).cast(),
            size,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    u64::try_from(info.ChangeTime)
        .ok()
        .filter(|ticks| *ticks > 0)
        .ok_or_else(|| io::Error::other("this file system keeps no change time"))
}

/// What a file's or directory's security descriptor says: its owner's SID, and its access list
/// as bytes (`None` for a null DACL, which grants everyone everything).
pub(crate) struct Security {
    pub(crate) owner: Vec<u8>,
    pub(crate) dacl: Option<Vec<u8>>,
}

/// The owner and access list of the file or directory open as `handle`, which must have been
/// opened with `READ_CONTROL`.
pub(crate) fn security_of(handle: BorrowedHandle<'_>) -> io::Result<Security> {
    let mut owner: PSID = std::ptr::null_mut();
    let mut dacl: *mut windows_sys::Win32::Security::ACL = std::ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `handle` is open for the call's length (the caller lends it). The three out
    // pointers are to locals the call writes a pointer to each; the group and SACL are not
    // asked for and their pointers are null, which the call allows. On success `owner` and
    // `dacl` point into `descriptor`, which the system allocated with `LocalAlloc` and which
    // `Allocated` frees with `LocalFree` when it drops, after both are copied out below.
    let got = unsafe {
        GetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if got != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(got as i32));
    }
    let _freed = Allocated(descriptor);
    if owner.is_null() {
        return Err(io::Error::other("its security descriptor names no owner"));
    }
    let owner = copy_sid(owner)?;
    let dacl = if dacl.is_null() {
        None
    } else {
        Some(copy_acl(dacl.cast_const().cast())?)
    };
    Ok(Security { owner, dacl })
}

/// Makes `owner` the owner of what `handle` has open and `acl` its whole access list,
/// protected from what its parent would pass down (`SetSecurityInfo`). `handle` must have been
/// opened with `WRITE_DAC` and `WRITE_OWNER`. `owner` must be exactly one SID's bytes and `acl`
/// exactly one access list's, its size in its header; anything else is refused before the call.
pub(crate) fn set_private(handle: BorrowedHandle<'_>, owner: &[u8], acl: &[u32]) -> io::Result<()> {
    if sid_length(owner) != Some(owner.len()) {
        return Err(io::Error::other("the owner given is not one SID"));
    }
    // A SID holds 32-bit sub-authorities, so it is handed over 4-aligned, in words.
    let mut aligned = [0u32; MOST_SID / 4];
    for (word, bytes) in aligned.iter_mut().zip(owner.chunks(4)) {
        let mut four = [0u8; 4];
        four[..bytes.len()].copy_from_slice(bytes);
        *word = u32::from_ne_bytes(four);
    }
    // The header's `AclSize`, bytes 2 and 3, as the words were made from the bytes (`to_ne`).
    let declared = acl.first().map(|word| {
        let header = word.to_ne_bytes();
        usize::from(u16::from_le_bytes([header[2], header[3]]))
    });
    if declared != Some(acl.len() * 4) {
        return Err(io::Error::other(
            "the access list given is not one access list",
        ));
    }
    // SAFETY: `handle` is open for the call's length (the caller lends it). `aligned` holds the
    // SID `owner` is, checked just above to be exactly as long as it says it is (at most
    // `MOST_SID` bytes, which `aligned` holds), and `acl` an access list checked to be exactly
    // as long as its header says, so the call reads nothing past either. Both are `u32`s, so
    // each is as aligned as a SID and an `ACL` must be. The call only reads them (the `*mut` the owner's type
    // asks for is never written through), and both outlive it. The group and SACL are null:
    // not set.
    let set = unsafe {
        SetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            aligned.as_mut_ptr().cast(),
            std::ptr::null_mut(),
            acl.as_ptr().cast(),
            std::ptr::null(),
        )
    };
    if set != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(set as i32));
    }
    Ok(())
}

/// How long the SID at the front of `bytes` says it is (8 bytes and 4 per sub-authority), where
/// it is a revision-1 SID of at most 15 sub-authorities that `bytes` holds whole.
pub(crate) fn sid_length(bytes: &[u8]) -> Option<usize> {
    let (&revision, &count) = (bytes.first()?, bytes.get(1)?);
    let length = 8 + 4 * usize::from(count);
    (revision == 1 && count <= 15 && length <= bytes.len()).then_some(length)
}

/// This process's own token, opened to be queried.
fn this_process_token() -> io::Result<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that is always valid and needs no
    // closing; `OpenProcessToken` takes it and writes one new handle to `token`, a local, or
    // leaves it null.
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened == 0 {
        return Err(io::Error::last_os_error());
    }
    owned(token)
}

/// Process `pid`, opened to be queried.
fn open_process(pid: u32) -> io::Result<OwnedHandle> {
    if pid == 0 {
        return Err(io::Error::other("pid 0 is the system's idle process"));
    }
    // SAFETY: `OpenProcess` takes three numbers and returns a new handle or null; it reads no
    // memory of this process.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    owned(raw)
}

/// `raw`, a handle the system just opened for us, owned, so it is closed when dropped. Null is
/// the error the call that returned it left.
fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a handle the system opened for this process a moment ago, by the call
    // whose return it is, checked just above to be neither null nor `INVALID_HANDLE_VALUE`.
    // Nothing else holds it, so it is ours to own and close once.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// The SID that the token information of `class` (`TokenUser` or `TokenOwner`, each a pointer
/// to a SID at its front, the SID itself after it) names, copied out.
fn token_sid(token: &OwnedHandle, class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u8>> {
    let mut needed = 0u32;
    // SAFETY: asking the size alone: a null buffer of length 0, which the call allows, and
    // `needed`, a local it writes the size to. `token` is a live handle we own.
    let sized = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    let why = io::Error::last_os_error();
    if sized != 0 || why.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
        return Err(why);
    }
    if needed == 0 || needed > MOST_TOKEN_INFORMATION {
        return Err(io::Error::other(format!(
            "the token's information is {needed} bytes"
        )));
    }
    // Words, so the pointer at the front is as aligned as the structure the call writes.
    let mut words = vec![0u64; (needed as usize).div_ceil(8)];
    let length = u32::try_from(words.len() * 8).map_err(io::Error::other)?;
    // SAFETY: `words` is a live, zeroed buffer of `length` bytes, at least `needed`, borrowed
    // exclusively for the call, which writes at most `length` bytes to it. `token` is a live
    // handle we own.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            words.as_mut_ptr().cast(),
            length,
            &mut needed,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
    // The SID the structure points to lies in this same buffer; it is found by its offset and
    // read with bounds-checked slicing, never through the pointer.
    let pointer = usize::from_ne_bytes(
        bytes[..size_of::<usize>()]
            .try_into()
            .map_err(io::Error::other)?,
    );
    let start = pointer
        .checked_sub(words.as_ptr() as usize)
        .filter(|start| *start >= size_of::<usize>() && *start < bytes.len())
        .ok_or_else(|| io::Error::other("the token's SID is not in what it wrote"))?;
    let sid = &bytes[start..];
    let length = sid_length(sid).ok_or_else(|| io::Error::other("the token's SID is not one"))?;
    Ok(sid[..length].to_vec())
}

/// The SID at `sid`, a pointer into a security descriptor the system gave us, copied out and
/// checked to be as long as it says.
fn copy_sid(sid: PSID) -> io::Result<Vec<u8>> {
    // SAFETY: `sid` is non-null (checked by the caller) and points to the owner SID inside a
    // descriptor `GetSecurityInfo` just returned and that is not yet freed, so it is a valid
    // SID; `GetLengthSid` only reads its header.
    let length = unsafe { GetLengthSid(sid) } as usize;
    if !(8..=MOST_SID).contains(&length) {
        return Err(io::Error::other(format!("the owner SID is {length} bytes")));
    }
    let mut copied = vec![0u8; length];
    // SAFETY: the system's SID at `sid` is `length` bytes, as it says (checked against at most
    // `MOST_SID` above), and lives until the descriptor is freed after this returns. `copied`
    // is a separate buffer of exactly `length` bytes, so the regions do not overlap and the
    // copy stays inside both.
    unsafe {
        std::ptr::copy_nonoverlapping(sid.cast_const().cast::<u8>(), copied.as_mut_ptr(), length)
    };
    if sid_length(&copied) != Some(length) {
        return Err(io::Error::other("the owner SID is not as long as it says"));
    }
    Ok(copied)
}

/// The access list at `acl`, a pointer into a security descriptor the system gave us, copied
/// out whole: its 8-byte header first, then as many bytes as the header says.
fn copy_acl(acl: *const u8) -> io::Result<Vec<u8>> {
    let mut header = [0u8; 8];
    // SAFETY: `acl` is non-null (checked by the caller) and points to the DACL inside a
    // descriptor `GetSecurityInfo` just returned and that is not yet freed; every ACL starts
    // with an 8-byte header. `header` is a separate local of 8 bytes.
    unsafe { std::ptr::copy_nonoverlapping(acl, header.as_mut_ptr(), header.len()) };
    let size = usize::from(u16::from_le_bytes([header[2], header[3]]));
    if !(header.len()..=MOST_ACL).contains(&size) {
        return Err(io::Error::other(format!(
            "the access list says it is {size} bytes"
        )));
    }
    let mut copied = vec![0u8; size];
    // SAFETY: the system's ACL at `acl` is `size` bytes, as its own header says (`AclSize`),
    // and lives until the descriptor is freed after this returns. `copied` is a separate
    // buffer of exactly `size` bytes, so the copy stays inside both.
    unsafe { std::ptr::copy_nonoverlapping(acl, copied.as_mut_ptr(), size) };
    Ok(copied)
}

/// Memory the system allocated for us (`LocalAlloc`), freed when this drops.
struct Allocated(PSECURITY_DESCRIPTOR);

impl Drop for Allocated {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is the descriptor `GetSecurityInfo` allocated for us with
            // `LocalAlloc`, freed here once, as its documentation asks, and never read after:
            // what was needed was copied out before this guard drops.
            unsafe { LocalFree(self.0) };
        }
    }
}
