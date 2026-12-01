#![allow(unsafe_code)]
use std::ffi::{CString, c_void};
use std::fs::{File, Permissions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

unsafe extern "C" {
    fn acl_init(entries: i32) -> *mut c_void;
    fn acl_set_fd(fd: i32, acl: *mut c_void) -> i32;
    fn acl_free(acl: *mut c_void) -> i32;
}

pub(crate) fn write_new_token(path: &Path, token: &str) -> io::Result<()> {
    // Install a complete, secured inode in one step. Concurrent hosts that
    // lose the rename race can immediately read the winner's entire token.
    let temporary =
        path.with_file_name(format!(".control-{}.tmp", super::generate_control_token()?));
    let from = CString::new(temporary.as_os_str().as_bytes())?;
    let to = CString::new(path.as_os_str().as_bytes())?;
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| {
        restrict(&file)?;
        writeln!(file, "{token}")?;
        file.sync_all()?;
        if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// Restricts an existing private token to its owner.
///
/// # Errors
///
/// Returns an error for an invalid file or failed permission update.
pub fn harden_runtime_token_permissions(path: &Path) -> io::Result<()> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    restrict(&file)
}

fn restrict(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.nlink() != 1 {
        return Err(io::Error::other(
            "expected a private, user-owned runtime token file",
        ));
    }
    // An inherited macOS ACL can grant access independently of the mode
    // bits. Clear it on the same open file before writing the secret.
    let acl = unsafe { acl_init(0) };
    if acl.is_null() {
        return Err(io::Error::last_os_error());
    }
    let result = unsafe { acl_set_fd(file.as_raw_fd(), acl) };
    let error = (result < 0).then(io::Error::last_os_error);
    unsafe { acl_free(acl) };
    if let Some(error) = error {
        return Err(error);
    }
    file.set_permissions(Permissions::from_mode(0o600))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_and_existing_tokens_are_owner_only() {
        let dir = std::env::temp_dir().join(format!("aku-private-token-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("control-token");
        write_new_token(&path, &"a".repeat(64)).unwrap();
        let token = File::open(&path).unwrap();
        assert_eq!(token.metadata().unwrap().mode() & 0o777, 0o600);
        token
            .set_permissions(Permissions::from_mode(0o644))
            .unwrap();
        harden_runtime_token_permissions(&path).unwrap();
        assert_eq!(token.metadata().unwrap().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
