//! Reads of the game's memory that fail instead of crash.
use core::mem::{MaybeUninit, size_of};

pub fn valid(at: usize) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&at)
}

/// A place a pointer to an object can lead to.
pub fn plain(at: usize) -> bool {
    valid(at) && at & 7 == 0
}

#[cfg(windows)]
unsafe fn copy(at: usize, to: *mut u8, len: usize) -> bool {
    use windows_sys::Win32::System::{Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess};
    let mut got = 0;
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as _, to.cast(), len, &mut got) != 0 && got == len }
}

#[cfg(unix)]
unsafe fn copy(at: usize, to: *mut u8, len: usize) -> bool {
    let (l, r) = (libc::iovec { iov_base: to.cast(), iov_len: len }, libc::iovec { iov_base: at as _, iov_len: len });
    unsafe { libc::process_vm_readv(libc::getpid(), &l, 1, &r, 1, 0) == len as isize }
}

/// `T` must be plain numbers.
pub fn read<T: Copy>(at: usize) -> Option<T> {
    let mut v = MaybeUninit::<T>::zeroed();
    (valid(at) && unsafe { copy(at, v.as_mut_ptr().cast(), size_of::<T>()) }).then(|| unsafe { v.assume_init() })
}

pub fn bytes(at: usize, len: usize) -> Option<Vec<u8>> {
    let mut v = vec![0u8; len];
    (valid(at) && unsafe { copy(at, v.as_mut_ptr(), len) }).then_some(v)
}

pub fn pointer(at: usize) -> Option<usize> {
    read::<usize>(at).filter(|&p| plain(p))
}

/// Writes where the game's own data is, also at places that are no multiple of 8: streams begin there when a mesh has an odd
/// number of points. `false`: nothing, or not all of it, could be written.
#[cfg(windows)]
pub fn write(at: usize, words: &[impl Copy]) -> bool {
    use windows_sys::Win32::System::{Diagnostics::Debug::WriteProcessMemory, Threading::GetCurrentProcess};
    let (mut done, len) = (0, size_of_val(words));
    valid(at) && unsafe { WriteProcessMemory(GetCurrentProcess(), at as _, words.as_ptr().cast(), len, &mut done) != 0 && done == len }
}
