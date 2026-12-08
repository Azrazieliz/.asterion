//! Future isolated-process fixture. Neither SQLite nor this fixture was run
//! in the source-only phase. The process grant must be configured up front.
use asterion_store::{host::ast_configure_process_memory,Result};
use rusqlite::ffi;

#[test]
fn actual_bundled_allocator_refuses_unadmitted_heap_growth()->Result<()>{
    assert_eq!(ast_configure_process_memory(32<<20),0);
    let admitted=unsafe{ffi::sqlite3_hard_heap_limit64(-1)};
    assert!(admitted>0 && admitted<=4<<20);
    let declined=unsafe{ffi::sqlite3_malloc64(u64::try_from(admitted)?+1)};
    assert!(declined.is_null());
    let control=unsafe{ffi::sqlite3_malloc(128)};
    assert!(!control.is_null());
    let current=unsafe{ffi::sqlite3_memory_used()};
    assert!(current>=128 && current<=admitted);
    unsafe{ffi::sqlite3_free(control)};
    Ok(())
}
