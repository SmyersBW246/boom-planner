//! The page talks to the physics through three functions: `alloc`, `call`
//! and `release`. A question goes in as UTF-8 JSON and the answer comes back as
//! UTF-8 JSON, with its length in the first four bytes.
use boom_data::session::App;
use std::cell::RefCell;

thread_local!(static APP: RefCell<App> = const { RefCell::new(App::new()) });

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` and `len` must come from `alloc`, or from `call` (length + 4).
#[no_mangle]
pub unsafe extern "C" fn release(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// # Safety
/// `ptr` and `len` must come from `alloc`. The question is freed here.
#[no_mangle]
pub unsafe extern "C" fn call(ptr: *mut u8, len: usize) -> *mut u8 {
    let q = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    let text = String::from_utf8_lossy(&q);
    let answer = APP.with(|a| a.borrow_mut().call(&text));
    let mut out = (answer.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(answer.as_bytes());
    Box::into_raw(out.into_boxed_slice()) as *mut u8
}
