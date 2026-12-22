// One synchronous transfer per instance. Rust owns every allocation.
// The caller writes only the allocated inputs and copies results before release.
use crate::preview::{self, Frame};
use std::cell::RefCell;

#[derive(Default)]
struct Transfer {
    parts: Vec<u8>,
    view: Vec<u8>,
    frame: Option<Frame>,
    error: String,
}

thread_local! {
    static STATE: RefCell<Transfer> = RefCell::default();
}

#[no_mangle]
pub extern "C" fn allocate(parts: usize, view: usize) -> usize {
    STATE.with_borrow_mut(|state| {
        *state = Transfer::default();
        if parts > 256 << 20
            || view > 256 << 20
            || state.parts.try_reserve_exact(parts).is_err()
            || state.view.try_reserve_exact(view).is_err()
        {
            state.error = "input allocation failed or exceeded 256 MiB".into();
            return 0;
        }
        state.parts.resize(parts, 0);
        state.view.resize(view, 0);
        state.parts.as_mut_ptr() as usize
    })
}

#[no_mangle]
pub extern "C" fn view_ptr() -> usize {
    STATE.with_borrow_mut(|s| s.view.as_mut_ptr() as usize)
}

#[no_mangle]
pub extern "C" fn render() -> u32 {
    STATE.with_borrow_mut(|s| {
        s.frame = None;
        match preview::render(&s.parts, &s.view, 1) {
            Ok(frame) => {
                s.frame = Some(frame);
                1
            }
            Err(error) => {
                s.error = error.to_string();
                0
            }
        }
    })
}

#[no_mangle]
pub extern "C" fn error_ptr() -> usize {
    STATE.with_borrow(|s| s.error.as_ptr() as usize)
}

#[no_mangle]
pub extern "C" fn error_len() -> usize {
    STATE.with_borrow(|s| s.error.len())
}

macro_rules! output {
    ($name:ident, $read:expr) => {
        #[no_mangle]
        pub extern "C" fn $name() -> usize {
            STATE.with_borrow(|s| s.frame.as_ref().map_or(0, $read))
        }
    };
}

output!(width, |f| f.width);
output!(height, |f| f.height);
output!(scale, |f| f.scale);
output!(rgba, |f| f.rgba.as_ptr() as usize);
output!(front, |f| f.front.as_ptr() as usize);

#[no_mangle]
pub extern "C" fn release() {
    STATE.with_borrow_mut(|s| *s = Transfer::default());
}
