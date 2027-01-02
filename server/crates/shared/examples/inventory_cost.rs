//! Run with cargo run --release -p xlqy3-shared --example inventory_cost.
//! Synthetic inputs only. Timings are median and p95 in ns. Allocation
//! counts include short-lived allocations, not RSS. No sockets or database.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    mem::size_of,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};
use xlqy3_shared::{
    encode::encode_s2c,
    equipment_progression::{InlayStack, InlayStat, RefineLine, RefineStat, RefineTier},
    models::{Inventory, ItemSlot, S2cMsg},
    v3::equipment::{V3Affix, V3EquipmentItem},
};
struct Meter;
static BYTES: AtomicUsize = AtomicUsize::new(0);
// SAFETY: forward every allocation and deallocation unchanged to System.
// Counting uses a non-allocating atomic and never calls into the allocator.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        BYTES.fetch_add(l.size(), Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static M: Meter = Meter;
fn item(i: usize, fancy: bool) -> ItemSlot {
    let mut v = ItemSlot {
        source_instance_id: (i + 1) as u64,
        name: "金鳞刀".into(),
        quantity: 1,
        wear: 100,
        wear_max: 100,
        kind: 0,
        ..Default::default()
    };
    if fancy {
        v.enchant = 10;
        v.gem_count = 1;
        v.inlay_stacks = vec![InlayStack {
            stat: InlayStat::Life,
            count: 8,
            bonus: 40,
        }];
        v.refine_lines = vec![
            RefineLine {
                stat: RefineStat::PhysicalAttackPercent,
                tier: RefineTier::Purple,
                value: 5,
            },
            RefineLine {
                stat: RefineStat::LifePercent,
                tier: RefineTier::Blue,
                value: 4,
            },
        ];
        v.innate_affixes = vec![V3Affix {
            id: "attack_pct".into(),
            label: "攻击".into(),
            value: 5,
            unit: "%".into(),
            is_gold: false,
        }];
    }
    v
}
fn main() {
    println!(
        "ItemSlot {} opt {} v3 {} box {} vec {}",
        size_of::<ItemSlot>(),
        size_of::<Option<ItemSlot>>(),
        size_of::<V3EquipmentItem>(),
        size_of::<Option<Box<ItemSlot>>>(),
        size_of::<Inventory>()
    );
    for (bag, store, fancy) in [
        (0, 0, false),
        (40, 0, false),
        (200, 100, true),
        (1000, 0, false),
        (1000, 0, true),
        (1000, 2000, true),
    ] {
        BYTES.store(0, Relaxed);
        let mut inv = Inventory::default();
        let base = BYTES.load(Relaxed);
        for i in 0..bag {
            inv.bag[i] = Some(item(i, fancy));
        }
        for i in 0..store {
            inv.store[i] = Some(item(i + 1000, fancy));
        }
        inv.normalize_source_item_order();
        let bytes = serde_json::to_vec(&inv).unwrap();
        let reload: Inventory = serde_json::from_slice(&bytes).unwrap();
        let wire = encode_s2c(&S2cMsg::Inventory {
            inv: inv.clone(),
            gold: 0,
            store_gold: 0,
            item_gold: 0,
            cloth_appearance: 0,
            weapon_appearance: 0,
            cloth_class_override: 0,
            weapon_class_override: 0,
            aura_tint: 0,
        });

        assert_eq!(reload.bag.len(), 1000);
        assert_eq!(reload.store.len(), 2000);
        assert_eq!(reload.bag, inv.bag);
        assert_eq!(reload.store, inv.store);
        let update = |n: &Inventory| S2cMsg::Inventory {
            inv: n.clone(),
            gold: 0,
            store_gold: 0,
            item_gold: 0,
            cloth_appearance: 0,
            weapon_appearance: 0,
            cloth_class_override: 0,
            weapon_class_override: 0,
            aura_tint: 0,
        };
        let change = || {
            let mut n = black_box(inv.clone());
            if let Some(v) = n.bag[0].as_mut() {
                v.wear -= 1;
            } else {
                n.bag[0] = Some(item(0, false));
            }
            n
        };
        BYTES.store(0, Relaxed);
        let mut next = change();
        let one = BYTES.load(Relaxed);
        next.normalize_source_item_order();
        let mut link = xlqy3_shared::inventory_sync::InventoryLink::new(true);
        link.send(update(&inv), false).unwrap();
        let mut alternate = false;
        let mut sync = || {
            alternate = !alternate;
            link.send(update(if alternate { &next } else { &inv }), false)
                .unwrap()
        };
        let delta = sync().len();
        BYTES.store(0, Relaxed);
        let mut n = change();
        black_box(n.normalize_source_item_order());
        let total = BYTES.load(Relaxed);
        fn measure<T>(mut f: impl FnMut() -> T) -> (u128, u128) {
            let mut a = Vec::with_capacity(101);
            for _ in 0..5 {
                black_box(f());
            }
            for _ in 0..101 {
                let t = Instant::now();
                black_box(f());
                a.push(t.elapsed().as_nanos());
            }
            a.sort();
            (a[50], a[95])
        }
        let edit = measure(|| {
            let mut n = change();
            black_box(n.normalize_source_item_order());
            n
        });
        let tx = measure(sync);
        let save = measure(|| serde_json::to_vec(&inv).unwrap());
        println!("{bag}/{store} fancy={fancy} base={base} save={} full={} sync={delta} cow={one} edit_alloc={total} edit_ns={edit:?} tx_ns={tx:?} save_ns={save:?}",bytes.len(),wire.len());
    }
}
