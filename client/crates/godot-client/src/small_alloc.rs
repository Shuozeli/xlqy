//! The allocator of the Android library.
//!
//! A frame makes thousands of small strings. The system allocator is slow at
//! that, above all on hardened Android builds, where it took a third of the
//! main thread: mimalloc serves them. Pictures and other large blocks stay with
//! the system, which returns their memory at once; mimalloc kept ~90 MB of them.

use std::alloc::{GlobalAlloc, Layout, System};

use mimalloc::MiMalloc;

const SMALL: usize = 4 * 1024;

pub struct SmallAlloc;

fn small(size: usize) -> bool {
    size <= SMALL
}

// SAFETY: a block's size says which allocator it came from, and `realloc`
// moves the block when the new size belongs to the other one.
unsafe impl GlobalAlloc for SmallAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if small(layout.size()) {
            MiMalloc.alloc(layout)
        } else {
            System.alloc(layout)
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if small(layout.size()) {
            MiMalloc.alloc_zeroed(layout)
        } else {
            System.alloc_zeroed(layout)
        }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if small(layout.size()) {
            MiMalloc.dealloc(block, layout);
        } else {
            System.dealloc(block, layout);
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        match (small(layout.size()), small(new_size)) {
            (true, true) => MiMalloc.realloc(block, layout, new_size),
            (false, false) => System.realloc(block, layout, new_size),
            _ => {
                let moved = self.alloc(Layout::from_size_align_unchecked(new_size, layout.align()));
                if !moved.is_null() {
                    std::ptr::copy_nonoverlapping(block, moved, layout.size().min(new_size));
                    self.dealloc(block, layout);
                }
                moved
            }
        }
    }
}
