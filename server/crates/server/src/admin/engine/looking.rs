//! Copies of many characters, without holding up the game.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use futures_util::{StreamExt, TryStreamExt};

use super::{Engine, Rules, Who, AT_ONCE};
use crate::admin::places::Character;
use crate::db::stored;
use crate::world::World;

/// How long one piece of work may go on taking characters from the world.
const SLICE: Duration = Duration::from_millis(1);
/// Characters read by one worker at a time.
const PAGE: usize = 32;

/// A copy of a character to look at.
pub(in crate::admin) struct Seen {
    pub name: String,
    pub online: bool,
    pub character: Character,
}

/// What looking at characters gave.
pub(in crate::admin) struct Looked<T> {
    pub found: Vec<T>,
    /// Characters whose save cannot be read.
    pub unreadable: Vec<String>,
}

impl Engine {
    /// Copy the characters `who` and hand each to `read`, which runs in a
    /// worker. Every character is looked at once, online or offline.
    pub(in crate::admin) async fn look<T: Send + 'static>(
        &self,
        who: &[Who],
        read: impl Fn(Seen, &Rules) -> Option<T> + Send + Sync + 'static,
    ) -> Result<Looked<T>> {
        let read = Arc::new(read);
        let pages = who.chunks(PAGE).map(<[Who]>::to_vec);
        let pages: Vec<_> = pages
            .map(|page| self.look_at_page(page, Arc::clone(&read)))
            .collect();
        let mut all = Looked {
            found: Vec::new(),
            unreadable: Vec::new(),
        };
        let mut looked = futures_util::stream::iter(pages).buffered(AT_ONCE);
        while let Some(page) = looked.try_next().await? {
            all.found.extend(page.found);
            all.unreadable.extend(page.unreadable);
        }
        Ok(all)
    }

    async fn look_at_page<T: Send + 'static>(
        &self,
        page: Vec<Who>,
        read: Arc<impl Fn(Seen, &Rules) -> Option<T> + Send + Sync + 'static>,
    ) -> Result<Looked<T>> {
        let mut online = Vec::new();
        let mut offline = Vec::new();
        let mut page = page;
        while !page.is_empty() {
            let copied = self.on_game(move |world| copy_online(world, page)).await?;
            online.extend(copied.online);
            offline.extend(copied.offline);
            page = copied.left;
        }
        if !offline.is_empty() {
            self.saves_written().await?;
        }
        let rules = self.rules();
        self.storage(move |storage_url| {
            let mut looked = Looked {
                found: Vec::new(),
                unreadable: Vec::new(),
            };
            looked
                .found
                .extend(online.into_iter().filter_map(|seen| read(seen, &rules)));
            for (account, name) in offline {
                match stored::load(storage_url, &account, &name) {
                    Ok(None) => {}
                    Ok(Some(stored::Stored { player, record, .. })) => {
                        let seen = Seen {
                            name,
                            online: false,
                            character: Character { player, record },
                        };
                        looked.found.extend(read(seen, &rules));
                    }
                    Err(error) => {
                        tracing::warn!(player = %name, error = %format!("{error:#}"), "admin: a save cannot be read");
                        looked.unreadable.push(name);
                    }
                }
            }
            Ok(looked)
        })
        .await
    }
}

struct Copied {
    online: Vec<Seen>,
    offline: Vec<Who>,
    /// Not looked at yet: the time was up.
    left: Vec<Who>,
}

fn copy_online(world: &mut World, mut page: Vec<Who>) -> Copied {
    let started = Instant::now();
    let mut copied = Copied {
        online: Vec::new(),
        offline: Vec::new(),
        left: Vec::new(),
    };
    while let Some((account, name)) = page.pop() {
        match world.online.get(&name) {
            Some(player) => copied.online.push(Seen {
                character: Character {
                    player: player.clone(),
                    record: world.v3.players.get(&name).cloned(),
                },
                name,
                online: true,
            }),
            None => copied.offline.push((account, name)),
        }
        if started.elapsed() >= SLICE {
            break;
        }
    }
    copied.left = page;
    copied
}
