//! The partner, the master and the apprentice of a character who was away.
//!
//! A character is bound to the others by name. The one who leaves, and the
//! one who takes a new name, can change only a character who is in the game;
//! whoever was away gets the new name, or hears of the end, at the next login.

use anyhow::Result;
use xlqy3_shared::models::PlayerState;

use crate::db::Ties;
use crate::world::{SharedWorld, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tie {
    Partner,
    Master,
    Prentice,
}

impl Tie {
    const ALL: [Self; 3] = [Self::Partner, Self::Master, Self::Prentice];

    fn of(self, player: &mut PlayerState) -> &mut String {
        match self {
            Self::Partner => &mut player.partner,
            Self::Master => &mut player.master,
            Self::Prentice => &mut player.prentice,
        }
    }

    /// The name with which the other one answers this tie.
    fn answer(self, other: &Ties) -> &str {
        match self {
            Self::Partner => &other.partner,
            Self::Master => &other.prentice,
            Self::Prentice => &other.master,
        }
    }
}

/// What the save says about those a character is bound to.
#[derive(Debug, Default)]
pub(super) struct Others(Vec<Ties>);

/// Read before the login takes its place in the world.
pub(super) async fn read_others(
    world: &SharedWorld,
    storage_url: &str,
    player: &PlayerState,
) -> Result<Others> {
    let mut player = player.clone();
    let ties = Tie::ALL.map(|tie| (tie, std::mem::take(tie.of(&mut player))));
    if ties.iter().all(|(_, name)| name.is_empty()) {
        return Ok(Others::default());
    }
    world.saves_written().await?;
    let (storage_url, me) = (storage_url.to_owned(), player.name);
    crate::runtime::storage_blocking(move || {
        let mut others = Vec::new();
        let mut leads_nowhere = false;
        for (tie, name) in ties.iter().filter(|(_, name)| !name.is_empty()) {
            let other = crate::db::ties_of(&storage_url, name)?;
            let answer = other.as_ref().map_or("", |other| tie.answer(other));
            leads_nowhere |= answer != me;
            // Whether the partner is somebody else's now.
            if !answer.is_empty() && answer != me {
                others.extend(crate::db::ties_of(&storage_url, answer)?);
            }
            others.extend(other);
        }
        if leads_nowhere {
            others.extend(crate::db::tied_to(&storage_url, &me)?);
        }
        Ok(Others(others))
    })
    .await
}

/// What the character is told once it is in the game.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum News {
    Renamed { old: String, new: String },
    Left { name: String },
    NobodyThere { name: String },
}

/// Gives `player` the new names of the others, and ends what has ended.
///
/// An old name can belong to a new character by now, so a name alone proves
/// nothing: what counts is who had the name and says to be bound to `player`.
pub(super) fn settle(world: &World, player: &mut PlayerState, others: &Others) -> Vec<News> {
    let find = |name: &str| {
        let online = world.online.get(name).map(|other| Ties {
            name: other.name.clone(),
            partner: other.partner.clone(),
            master: other.master.clone(),
            prentice: other.prentice.clone(),
            former_names: other.former_names.clone(),
        });
        online.or_else(|| others.0.iter().find(|other| other.name == name).cloned())
    };
    let me = player.name.clone();
    let mut news = Vec::new();
    for tie in Tie::ALL {
        let name = tie.of(player).clone();
        if name.is_empty() {
            continue;
        }
        let other = find(&name);
        if other.as_ref().is_some_and(|other| tie.answer(other) == me) {
            continue;
        }
        let renamed = (others.0.iter())
            .filter_map(|other| find(&other.name))
            .find(|other| tie.answer(other) == me && other.former_names.contains(&name));
        if let Some(renamed) = renamed {
            tie.of(player).clone_from(&renamed.name);
            news.push(News::Renamed {
                old: name,
                new: renamed.name,
            });
            continue;
        }
        let ended = match &other {
            None => News::NobodyThere { name },
            // Who leaves a master or an apprentice changes only itself, and
            // the other one goes to 天一居士, as in the original.
            Some(_) if tie != Tie::Partner => continue,
            Some(other) => {
                // The other half was away as well while `player` took a new
                // name, and still has the old one.
                let third = &other.partner;
                if !third.is_empty() && find(third).is_none_or(|third| third.partner != other.name)
                {
                    continue;
                }
                News::Left { name }
            }
        };
        tie.of(player).clear();
        crate::marriage::restore_login_relationship(player);
        news.push(ended);
    }
    news
}

pub(super) fn tell(world: &World, player: &str, news: Vec<News>) {
    for news in news {
        let text = match news {
            News::Renamed { old, new } => xlqy3_shared::tr!("『{}』改名叫『{}』了", old, new),
            News::Left { name } => xlqy3_shared::tr!("『{}』已经和你解除了关系", name),
            News::NobodyThere { name } => {
                xlqy3_shared::tr!("已经没有『{}』这个人了，你们的关系也解除了", name)
            }
        };
        let message = xlqy3_shared::models::S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text,
        };
        world.mailboxes.messages.post(player, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: &str = "留下的人";
    const GONE: &str = "离开的人";
    const NEW_NAME: &str = "离开的人改了名";
    const OTHER: &str = "第三个人";

    fn half(name: &str, partner: &str) -> PlayerState {
        PlayerState {
            name: name.into(),
            partner: partner.into(),
            married: true,
            favor: 30_000,
            ..PlayerState::default()
        }
    }

    /// `player` logs in to a save with the characters of `stored`, while
    /// `online` are in the game.
    async fn after_login(
        mut player: PlayerState,
        stored: &[PlayerState],
        online: &[PlayerState],
    ) -> (PlayerState, Vec<News>) {
        let folder = std::env::temp_dir().join(format!("xlqy-left-alone-{}", uuid::Uuid::new_v4()));
        let url = format!("sqlite:{}", folder.join("save.sqlite3").display());
        crate::db::save_player(&url, "acct-me", &player).unwrap();
        for (number, other) in stored.iter().enumerate() {
            crate::db::save_player(&url, &format!("acct-{number}"), other).unwrap();
        }
        let mut world = World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        for other in online {
            world.online.insert(other.name.clone(), other.clone());
        }
        let world = crate::world::share(world);
        world.save_to(&url);
        let others = read_others(&world, &url, &player).await.unwrap();
        let news = settle(&world.open(), &mut player, &others);
        let _ = std::fs::remove_dir_all(folder);
        (player, news)
    }

    #[tokio::test]
    async fn who_was_left_while_away_is_alone_after_the_login() {
        // Arrange
        let has_left = [
            (vec![half(GONE, "")], vec![]),
            (vec![half(GONE, OTHER), half(OTHER, GONE)], vec![]),
            (vec![half(GONE, LEFT)], vec![half(GONE, "")]),
        ];

        for (stored, online) in has_left {
            // Act
            let (player, news) = after_login(half(LEFT, GONE), &stored, &online).await;

            // Assert
            assert_eq!(news, [News::Left { name: GONE.into() }], "{stored:?}");
            assert_eq!((player.partner.as_str(), player.favor), ("", 0));
            assert!(!player.married);
        }
    }

    #[tokio::test]
    async fn a_pair_that_is_still_one_stays_one() {
        // Arrange: also when the other half is away and has an old name,
        // which nobody has now, or somebody new.
        let still_one = [
            (vec![half(GONE, LEFT)], vec![]),
            (vec![half(GONE, "")], vec![half(GONE, LEFT)]),
            (vec![half(GONE, "从前的名字")], vec![]),
            (vec![half(GONE, OTHER), half(OTHER, "")], vec![]),
        ];

        for (stored, online) in still_one {
            // Act
            let (player, news) = after_login(half(LEFT, GONE), &stored, &online).await;

            // Assert
            assert_eq!(news, [], "{stored:?}");
            assert_eq!((player.partner.as_str(), player.favor), (GONE, 30_000));
            assert!(player.married);
        }
    }

    #[tokio::test]
    async fn a_new_name_is_found_also_when_somebody_else_took_the_old_one() {
        // Arrange
        let renamed = PlayerState {
            former_names: vec![GONE.into(), "中间的名字".into()],
            ..half(NEW_NAME, LEFT)
        };
        // Somebody whom `LEFT` once left, and who does not know it yet.
        let before = half(OTHER, LEFT);
        let cases = [
            (vec![renamed.clone()], vec![]),
            (vec![renamed.clone(), half(GONE, "")], vec![]),
            (vec![before, renamed.clone()], vec![]),
            (vec![renamed.clone()], vec![renamed]),
        ];

        for (stored, online) in cases {
            // Act
            let (player, news) = after_login(half(LEFT, GONE), &stored, &online).await;

            // Assert
            let told = News::Renamed {
                old: GONE.into(),
                new: NEW_NAME.into(),
            };
            assert_eq!(news, [told], "{stored:?}");
            assert_eq!((player.partner.as_str(), player.favor), (NEW_NAME, 30_000));
            assert!(player.married);
        }
    }

    #[tokio::test]
    async fn nobody_is_bound_to_a_name_that_nobody_has() {
        // Arrange
        let mut player = half(LEFT, GONE);
        player.master = "没有的师傅".into();

        // Act
        let (player, news) = after_login(player, &[half(OTHER, LEFT)], &[]).await;

        // Assert
        assert_eq!(news.len(), 2);
        assert_eq!((player.partner, player.master), Default::default());
        assert!(!player.married);
    }

    #[tokio::test]
    async fn a_master_keeps_the_apprentice_under_the_new_name() {
        // Arrange
        let master = PlayerState {
            prentice: GONE.into(),
            ..half(LEFT, "")
        };
        let pupil = |name: &str, master: &str| PlayerState {
            master: master.into(),
            former_names: vec![GONE.into()],
            ..half(name, "")
        };

        // Act
        let (renamed, _) = after_login(master.clone(), &[pupil(NEW_NAME, LEFT)], &[]).await;
        // Whoever left pays, and the other one too: the original's rule.
        let (left, news) = after_login(master, &[pupil(GONE, "")], &[]).await;

        // Assert
        assert_eq!(renamed.prentice, NEW_NAME);
        assert_eq!((left.prentice.as_str(), news), (GONE, vec![]));
    }
}
