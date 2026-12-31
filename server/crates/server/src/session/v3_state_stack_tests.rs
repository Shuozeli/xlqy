//! A stack in 3.0's own bag moves on into the ordinary one by itself, and the
//! client must not show it in both.

use super::super::super::v3::take_items;
use super::super::super::world_job::turn::in_one_go;
use super::*;

const STACK: &str = "兽魂石";

/// A client whose state is large enough to wait for minutes.
fn stack_rig() -> Rig {
    let rig = rig(1_000);
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    rig.world.open().data_mut().items = items;
    rig
}

impl Rig {
    fn stack(&self, quantity: u64) {
        let mut world = self.world.open();
        let record = world.v3.ensure_player_record(&self.player);
        record.bag.add_item(STACK, 0, quantity, false, vec![]);
    }

    /// The timer that moves the stacks on.
    async fn move_on(&mut self, after: u64) -> Vec<V3StateWire> {
        let mut out = Out::new();
        let work = take_items(&mut self.player, &self.world, &mut out, true);
        in_one_go("3.0's rewards", work).await;
        self.turn(Turn::ByItself, after, out.take())
    }

    /// The player opens the bag.
    fn open_bag(&mut self, after: u64) -> Vec<V3StateWire> {
        let status = vec![Outgoing::v3_answer(true, String::new())];
        self.turn(Turn::Other, after, status)
    }

    /// Fills the ordinary bag up to `places` with things of one kind each.
    fn fill(&mut self, places: usize) {
        let world = self.world.open();
        let item = world.data.items.new_slot("暗龙冠", 1).expect("item");
        let mut player = world.online[NAME].clone();
        drop(world);
        for (place, slot) in player.inventory.bag.iter_mut().enumerate() {
            *slot = (place < places).then(|| item.clone());
        }
        self.world.open().online.insert(NAME.into(), player.clone());
        self.player = player;
    }
}

#[tokio::test]
async fn a_stack_that_the_open_bag_lists_leaves_it_when_it_moves() {
    // Arrange: a kill gives it, and the bag is opened before the timer.
    let mut rig = stack_rig();
    rig.stack(3);
    let opened = rig.open_bag(0);

    // Act
    let moved = rig.move_on(500).await;

    // Assert
    assert_eq!(opened[0].items.len(), 1);
    assert_eq!(moved.len(), 1);
    assert!(moved[0].items.is_empty());
}

#[tokio::test]
async fn stacks_that_were_left_over_leave_the_list_when_there_is_room() {
    // Arrange
    let mut rig = stack_rig();
    let places = rig.player.inventory.bag.len();
    rig.fill(places);
    rig.stack(3);
    let full = rig.move_on(0).await;
    rig.fill(places / 2);

    // Act
    let moved = rig.move_on(500).await;

    // Assert
    assert_eq!(full[0].items.len(), 1);
    assert_eq!(moved.len(), 1);
    assert!(moved[0].items.is_empty());
}

#[tokio::test]
async fn a_stack_that_the_client_never_saw_moves_without_the_state() {
    // Arrange
    let mut rig = stack_rig();
    rig.open_bag(0);
    rig.stack(3);

    // Act
    let moved = rig.move_on(500).await;

    // Assert
    assert!(moved.is_empty());
}

#[tokio::test]
async fn a_change_that_is_needed_now_goes_out_when_the_link_is_free_again() {
    // Arrange
    let mut rig = stack_rig();
    rig.stack(3);
    rig.open_bag(0);
    rig.behind.store(true, Ordering::Relaxed);
    let held = rig.move_on(500).await;
    rig.behind.store(false, Ordering::Relaxed);

    // Act
    let sent = rig.turn(Turn::ByItself, 600, Vec::new());

    // Assert
    assert!(held.is_empty());
    assert_eq!(sent.len(), 1);
}
