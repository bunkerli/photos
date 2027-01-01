//! Sends messages to the host as posts to a Dart port through the VM's `Dart_PostCObject`,
//! which the host hands over once ([crate::ffi::bunkerli_set_dart_post]). Unlike a function pointer
//! into an isolate, a port outlives nothing it should not: after a hot restart the old isolate's
//! ports are closed and a post to one is simply dropped, where calling its callback would crash.

use std::ffi::{CString, c_char, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

#[repr(C)]
#[derive(Clone, Copy)]
struct CArray {
    length: isize,
    values: *mut *mut CObject,
}

/// `Dart_CObject`'s value union, sized to its largest member (external typed data: 5 words).
#[repr(C)]
union CValue {
    as_int64: i64,
    as_string: *const c_char,
    as_array: CArray,
    _largest: [u64; 5],
}

/// `Dart_CObject` from `dart_native_api.h`.
#[repr(C)]
struct CObject {
    kind: i32,
    value: CValue,
}

const INT64: i32 = 3;
const STRING: i32 = 5;
const ARRAY: i32 = 6;

type PostCObject = unsafe extern "C" fn(port: i64, message: *mut CObject) -> bool;

static POST: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

pub fn set_post(post: *mut c_void) {
    POST.store(post, Ordering::Release);
}

/// Posts `[number, text]` to `port`. False when there is no port to post to (not set up yet, or
/// closed), in which case nothing is delivered.
pub fn post(port: i64, number: i64, text: &str) -> bool {
    let raw = POST.load(Ordering::Acquire);
    if raw.is_null() || port == 0 {
        return false;
    }
    let post: PostCObject = unsafe { std::mem::transmute::<*mut c_void, PostCObject>(raw) };
    let Ok(text) = CString::new(text.replace('\0', " ")) else { return false };
    let mut number = CObject { kind: INT64, value: CValue { as_int64: number } };
    let mut string = CObject { kind: STRING, value: CValue { as_string: text.as_ptr() } };
    let mut items = [&mut number as *mut CObject, &mut string as *mut CObject];
    let mut array = CObject { kind: ARRAY, value: CValue { as_array: CArray { length: 2, values: items.as_mut_ptr() } } };
    // The VM copies the message before returning, so everything here can be dropped after.
    unsafe { post(port, &mut array) }
}
