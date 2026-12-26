//! Personal profiles created on Windows inherit access from an explicit root DACL.

use std::{fs, path::Path};

use anyhow::Result;
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    },
    Storage::FileSystem::CreateDirectoryW,
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};
use windows_core::{HSTRING, PWSTR};

pub(super) fn create(root: &Path) -> Result<()> {
    if root.is_dir() {
        return Ok(());
    }
    if let Some(parent) = root.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let sid = user_sid()?;
    let sddl = HSTRING::from(format!("D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the descriptor is live through the synchronous directory creation.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl, SDDL_REVISION_1, &mut descriptor, None,
        )?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            ..Default::default()
        };
        let path = HSTRING::from(root.as_os_str());
        let result = CreateDirectoryW(&path, Some(&attributes));
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        match result {
            Err(error) if error.code() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS.to_hresult()
                && root.is_dir() => Ok(()),
            result => Ok(result?),
        }
    }
}

fn user_sid() -> Result<String> {
    let mut token = HANDLE::default();
    // TOKEN_USER and a maximum-length Windows SID fit in this aligned buffer.
    let mut info = [0usize; 32];
    let mut used = 0;
    let mut sid = PWSTR::null();
    // SAFETY: Windows fills the token buffer and allocates the SID string, which is freed below.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let result = GetTokenInformation(
            token, TokenUser, Some(info.as_mut_ptr().cast()), size_of_val(&info) as u32, &mut used,
        );
        let _ = CloseHandle(token);
        result?;
        let user = &*info.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut sid)?;
        let result = sid.to_string();
        let _ = LocalFree(Some(HLOCAL(sid.as_ptr().cast())));
        Ok(result?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_new_profile_without_changing_existing_directory() -> Result<()> {
        let parent = tempfile::tempdir()?;
        let profile = parent.path().join("profile");
        create(&profile)?;
        let sentinel = profile.join("data");
        fs::write(&sentinel, b"preserve")?;
        create(&profile)?;
        assert_eq!(fs::read(sentinel)?, b"preserve");
        Ok(())
    }
}
