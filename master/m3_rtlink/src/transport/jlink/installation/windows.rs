use super::Version;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};

pub(super) fn compatible(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0; 64];
    if file.read_exact(&mut header).is_err() || &header[..2] != b"MZ" {
        return false;
    }
    let pos = u32::from_le_bytes(header[60..].try_into().unwrap());
    let mut pe = [0; 6];
    if file.seek(SeekFrom::Start(u64::from(pos))).is_err()
        || file.read_exact(&mut pe).is_err()
        || &pe[..4] != b"PE\0\0"
    {
        return false;
    }
    match u16::from_le_bytes([pe[4], pe[5]]) {
        0x8664 => cfg!(target_arch = "x86_64"),
        0x014c => cfg!(target_arch = "x86"),
        0xaa64 => cfg!(target_arch = "aarch64"),
        _ => false,
    }
}

pub(super) fn version(path: &Path) -> Option<Version> {
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut()) };
    if size == 0 || size > 1024 * 1024 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    let mut raw = ptr::null_mut();
    let mut len = 0;
    let info = unsafe {
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0
            || VerQueryValueW(
                data.as_ptr().cast(),
                windows_sys::core::w!("\\"),
                &mut raw,
                &mut len,
            ) == 0
            || raw.is_null()
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        raw.cast::<VS_FIXEDFILEINFO>().read_unaligned()
    };
    let ms = info.dwFileVersionMS;
    let ls = info.dwFileVersionLS;
    (info.dwSignature == 0xfeef04bd && ms != 0).then_some([
        (ms >> 16) as u16,
        ms as u16,
        (ls >> 16) as u16,
        ls as u16,
    ])
}
