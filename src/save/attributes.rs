//! Gives the new version what the old one had besides its content.

use std::fs::File;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use rustix::fs::{XattrFlags, fchown, fgetxattr, flistxattr, fsetxattr};
use rustix::io::Errno;
use rustix::process::{Gid, Uid};

const LARGEST: usize = 16 << 20;

/// Attributes that the system sets by itself.
const SYSTEM: [&[u8]; 3] = [
    b"security.",
    b"com.apple.provenance",
    b"com.apple.lastuseddate",
];

pub(super) fn copy(old: &File, new: &File) -> io::Result<()> {
    let (wanted, given) = (old.metadata()?, new.metadata()?);
    if (wanted.uid(), wanted.gid()) != (given.uid(), given.gid()) {
        let result = fchown(
            new,
            Some(Uid::from_raw(wanted.uid())),
            Some(Gid::from_raw(wanted.gid())),
        );
        // A group that this user is not in cannot be given, and then the group
        // must not get more than it had.
        if result.is_err() {
            new.set_permissions(PermissionsExt::from_mode(wanted.mode() & 0o700))?;
            return extended(old, new);
        }
    }
    new.set_permissions(wanted.permissions())?;
    extended(old, new)?;
    access_list(old, new)
}

fn extended(old: &File, new: &File) -> io::Result<()> {
    let names = growing(|buffer| flistxattr(old, buffer))?.unwrap_or_default();
    for name in names
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
    {
        if SYSTEM.iter().any(|start| name.starts_with(start)) {
            continue;
        }
        if let Some(value) = growing(|buffer| fgetxattr(old, name, buffer))? {
            fsetxattr(new, name, &value, XattrFlags::empty())?;
        }
    }
    Ok(())
}

fn growing(read: impl Fn(&mut [u8]) -> rustix::io::Result<usize>) -> io::Result<Option<Vec<u8>>> {
    let mut buffer = vec![0; 256];
    loop {
        match read(&mut buffer) {
            Ok(length) => {
                buffer.truncate(length);
                return Ok(Some(buffer));
            }
            Err(Errno::RANGE) if buffer.len() < LARGEST => buffer = vec![0; buffer.len() * 4],
            Err(Errno::NODATA | Errno::NOTSUP) => return Ok(None),
            #[cfg(target_os = "macos")]
            Err(Errno::NOATTR) => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    }
}

/// On Linux the access control list is an extended attribute.
#[cfg(target_os = "linux")]
#[expect(clippy::unnecessary_wraps, reason = "the signature is that of macOS")]
fn access_list(_: &File, _: &File) -> io::Result<()> {
    Ok(())
}

#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "rustix wraps no safe way to copy an access control list"
)]
fn access_list(old: &File, new: &File) -> io::Result<()> {
    use rustix::fs::{CopyfileFlags, copyfile_state_alloc, copyfile_state_free, fcopyfile};
    let state = copyfile_state_alloc()?;
    // SAFETY: both descriptors are open for the whole call, and the state comes
    // from the function that makes them.
    let result = unsafe { fcopyfile(old, new, state, CopyfileFlags::ACL) };
    // SAFETY: the state is not used after this, and is released only here.
    unsafe { copyfile_state_free(state) }?;
    Ok(result?)
}
