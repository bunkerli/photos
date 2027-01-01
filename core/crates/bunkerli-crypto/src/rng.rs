//! Random bytes from the operating system, or from the host's `crypto` on the web.

#[cfg(not(target_arch = "wasm32"))]
pub fn fill(bytes: &mut [u8]) {
    use rand::RngCore;
    rand::rng().fill_bytes(bytes);
}

#[cfg(target_arch = "wasm32")]
unsafe extern "C" {
    fn bunkerli_random(ptr: *mut u8, len: usize);
}

#[cfg(target_arch = "wasm32")]
pub fn fill(bytes: &mut [u8]) {
    unsafe { bunkerli_random(bytes.as_mut_ptr(), bytes.len()) }
}
