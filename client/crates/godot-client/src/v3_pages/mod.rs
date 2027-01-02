//! The pages of XLQY 3.0 on the phone: 百宝囊, 工坊, 打宝 and 仙坛. What they
//! may do is decided in `xlqy_core::v3_ui`, as for the desktop; here is what
//! the player has chosen, what a tap leads to, and what the page shows.

mod altar;
mod farm;
mod filter;
mod make;
mod page;
mod projection;
mod raise;
mod wardrobe;
mod wardrobe_stage;
pub(crate) mod wheel;
mod workshop;

use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::equipment_recycle::EquipmentRecycleUiEvent;
use xlqy_core::i18n::display_name;
use xlqy_core::v3_ui::{Forge, V3ActionRequest, V3LiveState};

use crate::mobile_commands_impl::MobileCmd;
use crate::ui::{UiEvent, WorldSnapshot};

pub(crate) const FILTER: &str = "filter";
pub(crate) const WORKSHOP: &str = "craft";
pub(crate) const FARM: &str = "farm";
pub(crate) const ALTAR: &str = "altar";

/// What the server says about 3.0, and the character.
#[derive(Clone, Copy)]
struct Seen<'a> {
    world: &'a WorldSnapshot,
    live: Option<&'a V3LiveState>,
}

impl Seen<'_> {
    fn have(&self, name: &str) -> u64 {
        xlqy_core::v3_ui::count_item(Some(self.world), name)
    }

    fn icon(&self, name: &str) -> &str {
        let defs = self.world.item_defs.iter();
        let mut found = defs.filter(|def| def.name == name && !def.visual_asset_id.is_empty());
        found.next().map_or("", |def| def.visual_asset_id.as_str())
    }
}

/// What the player has chosen on the pages.
#[derive(Default)]
pub struct V3Pages {
    filter: filter::Filter,
    workshop: workshop::Workshop,
    farm: farm::Farm,
    altar: altar::Altar,
    forge: Forge,
    /// Changes with every tap and every step of the forge.
    revision: u64,
    /// The server was asked for its 3.0 state since entering the world.
    asked: bool,
    sheet: String,
    seen_seq: u64,
    recycle_open: bool,
    /// The window the server wants open, and a number that is new each time.
    wanted: (&'static str, u64),
    /// The answer to the last tap, when the phone gives it itself.
    notice: Option<String>,
    /// A key that must be tapped twice was tapped once.
    asked_twice: Option<String>,
}

fn v3(action: V3ActionRequest) -> UiEvent {
    UiEvent::V3Action(action)
}

/// The workshop's orders go the way of 活动大使 pages, as on the desktop. A new
/// state must be asked for: the answer is only a message.
fn workshop_order(command: String) -> Vec<UiEvent> {
    vec![
        UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(command)),
        v3(V3ActionRequest::Status),
    ]
}

impl V3Pages {
    /// Once a frame in the world: what the pages do without a tap.
    pub(crate) fn tick(
        &mut self,
        sheet: &str,
        world: &WorldSnapshot,
        now: f64,
        events: &mut Vec<UiEvent>,
    ) {
        let seq = crate::runtime::inbox::v3::seq();
        let entered = !std::mem::replace(&mut self.asked, true);
        if self.sheet != sheet {
            self.sheet = sheet.to_owned();
            self.notice = None;
            self.asked_twice = None;
            self.forge.stop();
            if sheet != ALTAR {
                self.altar.wardrobe.draft.on_close();
            }
            self.revision += 1;
            if matches!(sheet, FILTER | WORKSHOP | FARM | ALTAR) {
                events.push(v3(V3ActionRequest::Status));
            }
        }
        if entered {
            events.push(v3(V3ActionRequest::Status));
        }
        if seq != self.seen_seq {
            self.seen_seq = seq;
            crate::runtime::inbox::v3::with_latest(|live| self.receive(live, seq, now));
        }
        if sheet == ALTAR && self.altar.wheel.tick(now) {
            self.revision += 1;
        }
        let recycle_open = world.equipment_recycle.open;
        if recycle_open && !self.recycle_open {
            self.workshop.tab = "recycle";
        }
        self.recycle_open = recycle_open;
        if self.forge.cast.is_some() {
            if let Some(command) = self.forge.tick(Some(world), now) {
                events.extend(workshop_order(command));
            }
            if self.forge.cast.as_ref().is_none_or(|cast| cast.sent_at.is_some()) {
                self.revision += 1;
            }
        }
    }

    fn receive(&mut self, live: Option<&V3LiveState>, seq: u64, now: f64) {
        let Some(live) = live else {
            // Another session began: its rules and pulls are not known yet.
            self.asked = false;
            self.filter = filter::Filter::default();
            self.altar = altar::Altar::default();
            return;
        };
        self.filter.receive(live);
        self.altar.receive(live, now);
        match live.open_sheet {
            1 => {
                self.farm.tab = "realm";
                self.wanted = (FARM, seq);
            }
            2 => {
                self.altar.tab = "gacha";
                self.wanted = (ALTAR, seq);
            }
            _ => {}
        }
    }

    /// The events of a tap on one of the pages; `None` for any other command.
    pub(crate) fn command(
        &mut self,
        cmd: &MobileCmd,
        world: &WorldSnapshot,
        now: f64,
    ) -> Option<Vec<UiEvent>> {
        let notice = self.notice.take();
        let events = crate::runtime::inbox::v3::with_latest(|live| {
            self.resolve(cmd, Seen { world, live }, now)
        });
        let Some(events) = events else {
            self.notice = notice;
            return None;
        };
        self.revision += 1;
        // Any other tap in between takes the first one back.
        let asked = format!("{}.{}", cmd.verb, cmd.arg);
        self.asked_twice.take_if(|open| *open != asked);
        Some(events)
    }

    fn resolve(&mut self, cmd: &MobileCmd, seen: Seen, now: f64) -> Option<Vec<UiEvent>> {
        let arg = cmd.arg.as_str();
        let picked = u8::try_from(cmd.a).unwrap_or(0);
        let batches = u64::try_from(cmd.a).unwrap_or(1);
        let one = |action| Some(vec![v3(action)]);
        match cmd.verb.as_str() {
            "v3_tab" => return Some(self.go_to(arg)),
            // From an item of the bag to the page it is used on.
            "v3_open" => {
                self.farm.go_to(arg);
                self.altar.go_to(arg);
                if arg == "wardrobe" {
                    self.wanted = (ALTAR, self.revision.wrapping_add(1));
                    return one(V3ActionRequest::Status);
                }
                if arg == "recycle" {
                    self.workshop.go_to(arg);
                    let open = UiEvent::EquipmentRecycle(EquipmentRecycleUiEvent::Open);
                    return Some(vec![open]);
                }
            }
            "v3_refresh" => return one(V3ActionRequest::Status),

            "farm_filter" => self.farm.filter = picked,
            "farm_travel" => return one(V3ActionRequest::LandScrollTravel(arg.into())),
            "farm_tide_walk" => return Some(self.walk_to_tide(seen, cmd.a)),
            "tower_challenge" => return one(V3ActionRequest::TowerChallenge),
            "realm_travel" => return one(V3ActionRequest::SecretRealmTravel(arg.into())),
            "realm_travel_timed" => {
                return one(V3ActionRequest::SecretRealmTravelTimed {
                    id: arg.into(),
                    minutes: u32::try_from(cmd.a).unwrap_or(0),
                });
            }

            "gacha_pull" => {
                self.altar.wheel.ask(1, now);
                return one(V3ActionRequest::GachaPull);
            }
            "gacha_pull_ten" => {
                self.altar.wheel.ask(10, now);
                return one(V3ActionRequest::GachaPull10);
            }
            "gacha_next" => self.altar.wheel.next(now),
            "gacha_card" => self.altar.wheel.turn_card(cmd.a, now),
            "gacha_quick" => self.altar.wheel.toggle_quick(),
            "title_filter" => self.altar.title_filter = picked,
            "title_owned" => self.altar.owned_only = !self.altar.owned_only,
            "title_show" => self.altar.shown_title = arg.into(),
            "title_wear" => {
                self.altar.shown_title = arg.into();
                return one(V3ActionRequest::EquipTitle(arg.into()));
            }
            "title_hide" => return one(V3ActionRequest::EquipTitle(String::new())),

            "wardrobe_cat" => self.altar.wardrobe.category = picked,
            "wardrobe_pet_filter" => {
                self.altar.wardrobe.pet_filter = picked;
                self.altar.wardrobe.pet_page = 0;
            }
            "wardrobe_pet_page" => {
                self.altar.wardrobe.pet_page = usize::try_from(cmd.a).unwrap_or(0);
            }
            "wardrobe_preview" => self.altar.wardrobe.select_preview(arg, seen),
            "wardrobe_dir" => self.altar.wardrobe.draft.rotate(cmd.a.clamp(-1, 1) as i8),
            "wardrobe_reset_preview" => self.altar.wardrobe.reset_preview(seen),
            "wardrobe_confirm" => return Some(self.altar.wardrobe.confirm(seen)),
            "wardrobe_apply" => return one(V3ActionRequest::ApplyCosmetic(arg.into())),
            "wardrobe_unlock" => return one(V3ActionRequest::UnlockCosmetic(arg.into())),

            "revert_body" => return one(V3ActionRequest::RevertBody),
            "bag_recycle_all" => return one(V3ActionRequest::OneClickRecycle),
            "bag_recycle_slot" => {
                let slot = u16::try_from(cmd.a).unwrap_or(0);
                return one(V3ActionRequest::RecycleBagSlot(slot));
            }
            "filter_edit" => self.filter.edit_rule(arg, cmd.a),
            "filter_save" => {
                return one(V3ActionRequest::UpdateEquipFilterRule(
                    self.filter.rule.clone(),
                ));
            }
            "filter_save_recycle" => {
                return Some(vec![
                    v3(V3ActionRequest::UpdateEquipFilterRule(
                        self.filter.rule.clone(),
                    )),
                    v3(V3ActionRequest::OneClickRecycle),
                ]);
            }

            "forge_pick" => {
                self.forge.stop();
                self.workshop.pick(arg);
            }
            "forge_goal" => self.forge.goal = picked.clamp(1, 16),
            "forge_once" => self.start_forge(seen, false, now),
            "forge_run" => self.start_forge(seen, true, now),
            "forge_stop" => self.forge.stop(),
            "forge_owned" => self.workshop.owned_only = !self.workshop.owned_only,
            "forge_inlay" => return Some(self.workshop.order(seen, "inlay", &format!(":{}", cmd.a))),
            "forge_enchant" => return Some(self.workshop.enchant(seen, arg)),
            "forge_upgrade" => return Some(self.workshop.order(seen, "upgrade", "")),
            "pet_filter" => self.workshop.pet_filter = picked,
            "pet_aptitude" => return Some(self.workshop.order(seen, "pet_aptitude", "")),
            "pet_spirit_revive" => return Some(self.workshop.order(seen, "pet_revive", "")),
            "pet_spring" => return Some(self.workshop.pet_spring(seen, arg)),
            "mount_tier" => return Some(self.workshop.order(seen, "mount_tier", "")),

            "purify_family" => self.workshop.purify_family = picked,
            "purify" => {
                let recipe_id = arg.into();
                return one(V3ActionRequest::FilterPurify { recipe_id, batches });
            }
            "alchemy_track" => self.workshop.alchemy_track = picked,
            "alchemy_make" => {
                let recipe_id = arg.into();
                return one(V3ActionRequest::AlchemyCraft { recipe_id, batches });
            }
            "repair_with_kits" => return one(V3ActionRequest::MaterialRepair(arg.into())),
            _ => return None,
        }
        Some(Vec::new())
    }

    fn go_to(&mut self, tab: &str) -> Vec<UiEvent> {
        self.forge.stop();
        match self.sheet.as_str() {
            WORKSHOP => {
                self.workshop.go_to(tab);
                if tab == "recycle" {
                    return vec![UiEvent::EquipmentRecycle(EquipmentRecycleUiEvent::Open)];
                }
            }
            FARM => self.farm.go_to(tab),
            ALTAR => self.altar.go_to(tab),
            _ => {}
        }
        Vec::new()
    }

    fn start_forge(&mut self, seen: Seen, run: bool, now: f64) {
        self.forge.notice = None;
        let target = self.workshop.target(seen);
        if let Some((target, item)) = target.and_then(|t| Some((t, t.item(seen.world)?))) {
            self.forge.start(target, item, run, now);
        }
    }

    fn walk_to_tide(&mut self, seen: Seen, place: i32) -> Vec<UiEvent> {
        use xlqy_core::v3_ui::{click_chat_coord, UiChatCoord, UiChatCoordClickResult};
        let board = seen.live.and_then(|live| live.sky_board.as_ref());
        let tide = usize::try_from(place).ok().and_then(|place| board?.tide_maps.get(place));
        let Some((map_name, [x, y])) = tide else { return Vec::new() };
        let coord = UiChatCoord { map_name: map_name.clone(), x: *x, y: *y };
        match click_chat_coord(&seen.world.char.map, &coord) {
            UiChatCoordClickResult::WalkTo { x, y } => vec![UiEvent::MinimapWalk { x, y }],
            UiChatCoordClickResult::UseLandScrollHint(hint) => {
                self.notice = Some(hint);
                Vec::new()
            }
        }
    }

    pub(crate) fn wheel_frame(&self, now: f64) -> wheel::WheelFrame {
        self.altar.wheel.frame(now)
    }

    pub(crate) fn wheel_sparks(&self) -> Vec<wheel::Spark> {
        self.altar.wheel.sparks()
    }
}

/// `name have/need · …`, and whether there is enough of all.
fn needs(seen: Seen, list: &[(&str, u64)]) -> (String, bool) {
    let mut parts = Vec::new();
    let mut enough = true;
    for (name, need) in list {
        let have = seen.have(name);
        enough &= have >= *need;
        parts.push(format!("{} {have}/{need}", display_name(name)));
    }
    (parts.join(" · "), enough)
}

#[cfg(test)]
mod tests;
