//! The page talks to the physics through `alloc`, `release` and `call`
//! (or `plan` and `add` for the national planner). A question goes in as UTF-8 JSON and the answer comes back as
//! UTF-8 JSON, with its length in the first four bytes.
use boom_data::{planner::Planner, session::App};
use std::cell::RefCell;

thread_local!(static APP: RefCell<App> = const { RefCell::new(App::new()) });
thread_local!(static PLANNER: RefCell<Planner> = const { RefCell::new(Planner::new()) });

unsafe fn taken(ptr: *mut u8, len: usize) -> Box<[u8]> {
    Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len))
}

fn reply(answer: &str) -> *mut u8 {
    let mut out = (answer.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(answer.as_bytes());
    Box::into_raw(out.into_boxed_slice()) as *mut u8
}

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
    let text = String::from_utf8_lossy(&taken(ptr, len)).into_owned();
    reply(&APP.with(|a| a.borrow_mut().call(&text)))
}

/// The same for the national planner.
/// # Safety
/// As for `call`.
#[no_mangle]
pub unsafe extern "C" fn plan(ptr: *mut u8, len: usize) -> *mut u8 {
    let text = String::from_utf8_lossy(&taken(ptr, len)).into_owned();
    reply(&PLANNER.with(|p| p.borrow_mut().call(&text)))
}

/// Gives the planner a file: the terrain (kind 0) or a forecast hour (kind 1).
/// # Safety
/// As for `call`.
#[no_mangle]
pub unsafe extern "C" fn add(kind: u32, ptr: *mut u8, len: usize) -> *mut u8 {
    let b = taken(ptr, len);
    let r = PLANNER.with(|p| {
        let mut p = p.borrow_mut();
        if kind == 0 { p.add_terrain(&b) } else { p.add_hour(&b) }
    });
    reply(&match r {
        Ok(()) => "{}".into(),
        Err(e) => format!("{{\"error\":\"{e}\"}}"),
    })
}
