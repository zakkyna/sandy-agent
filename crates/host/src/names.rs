//! When two file names are one file on this computer.

/// Equal for two names that the disk treats as the same: on a Mac, capitals do
/// not count, nor whether an accent is part of its letter or written after it.
#[cfg(target_os = "macos")]
pub(crate) fn one_name(name: &str) -> String {
    use core_foundation_sys::base::{CFIndex, CFRange, CFRelease, kCFAllocatorDefault};
    use core_foundation_sys::string::*;
    let units: Vec<u16> = name.encode_utf16().collect();
    // SAFETY: the string is made here, given the length of each buffer, read
    // within its own length and released once.
    unsafe {
        let text = CFStringCreateMutable(kCFAllocatorDefault, 0);
        if text.is_null() {
            return name.to_lowercase();
        }
        CFStringAppendCharacters(text, units.as_ptr(), units.len() as CFIndex);
        CFStringFold(text, kCFCompareCaseInsensitive, std::ptr::null());
        CFStringNormalize(text, kCFStringNormalizationFormD);
        let length = CFStringGetLength(text);
        let mut folded = vec![0u16; length as usize];
        let range = CFRange {
            location: 0,
            length,
        };
        CFStringGetCharacters(text, range, folded.as_mut_ptr());
        CFRelease(text.cast_const().cast());
        String::from_utf16_lossy(&folded)
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn one_name(name: &str) -> String {
    name.to_lowercase()
}
