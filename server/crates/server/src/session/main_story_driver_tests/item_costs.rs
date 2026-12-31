//! Items that change the thing in the 生活技能 grid are used up by it.

use super::*;

const TALISMAN: &str = "70级坐骑升级符";
const STEPS: [(&str, &str); 3] = [("锦簇", "烨火"), ("青黛", "风火"), ("御天", "逐仙")];

/// A character with `talismans` in bag slot 0 and `grid` in the 生活技能 grid.
async fn with_grid(talismans: u16, grid: &[&str]) -> Story {
    let mut story = Story::new(
        "坐骑升级",
        Seed {
            items: &[(TALISMAN, talismans)],
            level: 80,
            ..Seed::default()
        },
    )
    .await;
    let slots: Vec<_> = {
        let world = story.world.lease().await;
        let items = &world.data.items;
        grid.iter()
            .map(|name| items.new_slot(name, 1).unwrap())
            .collect()
    };
    for (index, slot) in slots.into_iter().enumerate() {
        story.player.inventory.craft[index] = Some(slot);
    }
    story
}

fn grid(story: &Story) -> Vec<&str> {
    let slots = story.player.inventory.craft.iter().flatten();
    slots.map(|item| item.name.as_str()).collect()
}

fn click() -> C2sMsg {
    C2sMsg::UseItem {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 0,
    }
}

async fn use_talisman(story: &mut Story) {
    story.send(click()).await;
    if story.player.pending_item_use.is_some() {
        story.finish_item_preparation().await;
    }
}

#[tokio::test]
async fn each_mount_costs_one_talisman_and_changes_once() {
    for (before, after) in STEPS {
        // Arrange
        let mut story = with_grid(3, &[before]).await;

        // Act
        use_talisman(&mut story).await;
        let once = (grid(&story).join(","), story.count(TALISMAN));
        use_talisman(&mut story).await;
        let twice = (grid(&story).join(","), story.count(TALISMAN));

        // Assert: the second finds no 70级 mount and stays.
        assert_eq!(once, (after.to_owned(), 2), "{before}");
        assert_eq!(twice, (after.to_owned(), 2), "{before}");
    }
}

#[tokio::test]
async fn the_last_talisman_is_gone() {
    for (before, after) in STEPS {
        // Arrange
        let mut story = with_grid(1, &[before]).await;

        // Act
        use_talisman(&mut story).await;

        // Assert
        assert_eq!((grid(&story), story.count(TALISMAN)), (vec![after], 0));
        assert!(story.player.inventory.bag[0].is_none());
    }
}

#[tokio::test]
async fn a_full_bag_changes_nothing_about_the_cost() {
    for (before, after) in STEPS {
        // Arrange
        let mut story = with_grid(3, &[before]).await;
        let filler = {
            let world = story.world.lease().await;
            world.data.items.new_slot("经验丹", 1).unwrap()
        };
        for slot in story.player.inventory.bag.iter_mut().skip(1) {
            *slot = Some(filler.clone());
        }

        // Act
        use_talisman(&mut story).await;

        // Assert
        assert_eq!((grid(&story), story.count(TALISMAN)), (vec![after], 2));
    }
}

#[tokio::test]
async fn whatever_else_lies_in_the_grid_costs_nothing_and_stays() {
    for other in [
        &[][..],
        &["雷霆"],
        &["灵风"],
        &["烨火"],
        &["天灵焰"],
        &["乱羽"],
        &["耀仙"],
        &["锦簇", "锦簇"],
        &["锦簇", "青黛"],
        &[TALISMAN],
    ] {
        // Arrange
        let mut story = with_grid(3, other).await;

        // Act
        use_talisman(&mut story).await;

        // Assert
        assert_eq!(grid(&story), other);
        assert_eq!(story.player.inventory.bag[0].as_ref().unwrap().quantity, 3);
    }
}

#[tokio::test]
async fn two_quick_clicks_change_one_mount_for_one_talisman() {
    for (before, after) in STEPS {
        // Arrange
        let mut story = with_grid(3, &[before]).await;

        // Act: the second click comes while the first is being prepared.
        story.send(click()).await;
        story.send(click()).await;
        story.finish_item_preparation().await;

        // Assert
        assert!(story.player.pending_item_use.is_none());
        assert_eq!((grid(&story), story.count(TALISMAN)), (vec![after], 2));
    }
}

#[tokio::test]
async fn nobody_changes_a_mount_while_riding_another() {
    for (before, _) in STEPS {
        // Arrange
        let mut story = with_grid(3, &[before]).await;
        let mount = {
            let world = story.world.lease().await;
            world.data.items.new_slot("逐仙", 1).unwrap()
        };
        story.player.inventory.equip[8] = Some(mount);
        story.player.mount_active = true;
        story.player.mount_id = 1;
        assert!(story.player.is_mounted());

        // Act
        use_talisman(&mut story).await;

        // Assert
        let result = (grid(&story).join(","), story.count(TALISMAN));
        assert_eq!(result, (before.to_owned(), 3));
    }
}
