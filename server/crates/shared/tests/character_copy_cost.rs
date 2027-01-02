//! A copy of a character stays cheap.
//!
//! The server copies a character for every world job and transaction, many
//! times a second per player. In December 2026 each copy moved every bag,
//! store, sale and craft slot, and a crowded map starved the timers of
//! everyone on it. The big parts are now `Shared`; this test fails when a
//! field added to `PlayerState` or `Inventory` makes copies expensive again:
//! wrap that field in `xlqy3_shared::shared_part::Shared`.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
};

use xlqy3_shared::models::{ItemSlot, PlayerState, SkillEntry};

struct Counting;

static BYTES: AtomicUsize = AtomicUsize::new(0);
static CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        CALLS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The heap a copy may take: short names and timers, never whole containers.
const MAX_BYTES: usize = 8 * 1024;
const MAX_CALLS: usize = 64;

fn item(index: usize) -> ItemSlot {
    serde_json::from_value(serde_json::json!({
        "source_instance_id": index + 1,
        "name": format!("物品{index}"),
        "quantity": 1, "enchant": 0, "bound": false
    }))
    .expect("item slot")
}

/// A long-lived character: every container full.
fn veteran() -> PlayerState {
    let mut player = PlayerState::default();
    let inventory = &mut player.inventory;
    for slots in [
        &mut inventory.equip,
        &mut inventory.bag,
        &mut inventory.quick,
        &mut inventory.craft,
        &mut inventory.sale,
        &mut inventory.store,
        &mut inventory.trade,
    ] {
        for (index, slot) in slots.iter_mut().enumerate() {
            *slot = Some(item(index));
        }
    }
    for index in 0..80 {
        player.skills.push(SkillEntry {
            skill_id: format!("流派/{index}"),
            name: format!("技能{index}"),
            ..serde_json::from_value(serde_json::json!({"name": "技能", "level": 1, "cooldown_ticks": 0})).unwrap()
        });
        player.task_vars.insert(format!("变量{index}"), 1);
        player.task_strings.insert(format!("文字{index}"), "值".into());
        player.task_log.push(format!("任务{index}"));
        player.task_state.source_logs.insert(format!("任务{index}"), 1);
    }
    player
}

#[test]
fn copying_a_character_does_not_copy_its_containers() {
    // Arrange
    let player = veteran();
    let (bytes, calls) = (
        BYTES.load(Ordering::Relaxed),
        CALLS.load(Ordering::Relaxed),
    );

    // Act
    let copy = std::hint::black_box(player.clone());

    // Assert
    let bytes = BYTES.load(Ordering::Relaxed) - bytes;
    let calls = CALLS.load(Ordering::Relaxed) - calls;
    println!("one copy: {bytes} bytes in {calls} allocations");
    assert!(
        bytes <= MAX_BYTES && calls <= MAX_CALLS,
        "one copy of a character takes {bytes} bytes in {calls} allocations \
         (limits {MAX_BYTES} / {MAX_CALLS}): wrap the new field in Shared"
    );
    assert!(copy.inventory.bag.is_same(&player.inventory.bag));

    // Keep allocation checks in the same test so parallel tests cannot
    // add to the process-wide counters. Budget one 40-cell page plus its
    // short names and directory. A second edit on that page is in place.
    let mut inv = copy.inventory;
    let start = BYTES.load(Ordering::Relaxed);
    inv.bag[999].as_mut().unwrap().quantity = 2;
    let one_page = BYTES.load(Ordering::Relaxed) - start;
    inv.bag[998].as_mut().unwrap().quantity = 3;
    let same_page = BYTES.load(Ordering::Relaxed) - start - one_page;
    let start = BYTES.load(Ordering::Relaxed);
    inv.store[1999].as_mut().unwrap().quantity = 4;
    let warehouse_page = BYTES.load(Ordering::Relaxed) - start;
    assert!(one_page < 24 * 1024, "bag page allocated {one_page} bytes");
    assert_eq!(same_page, 0);
    assert!(warehouse_page < 24 * 1024, "store page allocated {warehouse_page} bytes");
    assert_eq!(player.inventory.bag[999].as_ref().unwrap().quantity, 1);
    assert_eq!(player.inventory.store[1999].as_ref().unwrap().quantity, 1);
}
