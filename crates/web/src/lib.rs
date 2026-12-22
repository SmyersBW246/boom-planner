//! The page talks to the physics through `alloc`, `release`, `plan` and `add`. A question goes in as UTF-8 JSON and the answer comes back as
//! UTF-8 JSON, with its length in the first four bytes.
use boom_data::planner::Planner;
use std::cell::RefCell;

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
/// `ptr` and `len` must come from `alloc`, or from `plan` or `add` (length + 4).
#[no_mangle]
pub unsafe extern "C" fn release(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// Answers a question.
/// # Safety
/// `ptr` and `len` must come from `alloc`. The question is freed here.
#[no_mangle]
pub unsafe extern "C" fn plan(ptr: *mut u8, len: usize) -> *mut u8 {
    let text = String::from_utf8_lossy(&taken(ptr, len)).into_owned();
    reply(&PLANNER.with(|p| p.borrow_mut().call(&text)))
}

/// Gives the planner a file: the terrain (kind 0), a forecast hour (kind 1),
/// the upper air (kind 2), or distances from land (kind 3) or from land where
/// people live (kind 4).
/// # Safety
/// As for `plan`.
#[no_mangle]
pub unsafe extern "C" fn add(kind: u32, ptr: *mut u8, len: usize) -> *mut u8 {
    let b = taken(ptr, len);
    let r = PLANNER.with(|p| {
        let mut p = p.borrow_mut();
        match kind { 0 => p.add_terrain(&b), 1 => p.add_hour(&b), 3 | 4 => p.add_away(&b, kind == 4), _ => p.add_upper(&b) }
    });
    reply(&match r {
        Ok(()) => "{}".into(),
        Err(e) => format!("{{\"error\":\"{e}\"}}"),
    })
}
