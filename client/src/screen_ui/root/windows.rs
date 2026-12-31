//! Draws one open window: which view belongs to which `WindowId`.

use bevy_egui::egui;

use super::{ScreenUiRuntime, SourcePlane};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_window(
    context: &egui::Context,
    source_plane: SourcePlane,
    window: crate::ui::WindowId,
    view: &crate::ui::ViewState,
    world: &crate::ui::WorldSnapshot,
    model: &crate::ui::UiModel,
    npc_placements: &[xlqy_core::MapNpcPlacement],
    npc_search: Option<&crate::ui::NpcSearchView>,
    assets: &super::super::assets::ScreenAssets,
    now: f64,
    runtime: &mut ScreenUiRuntime,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut xlqy_testkit::UiRenderTree,
) {
    match window {
        crate::ui::WindowId::Character => {
            if let Some(character) = &view.character {
                let rt = &mut *runtime;
                super::super::character::draw_with_v3(
                    context,
                    source_plane,
                    character,
                    Some(&mut rt.v3_hud),
                    &mut rt.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::Inventory => {
            if let Some(inventory) = &view.inventory {
                let rt = &mut *runtime;
                super::super::inventory::draw(
                    context,
                    source_plane,
                    assets,
                    world,
                    inventory,
                    view.item_menu.is_some(),
                    view.cursor.is_some(),
                    &mut rt.v3_hud,
                    &mut rt.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::Skill => {
            if let Some(skill) = view.skill.as_ref() {
                super::super::skills::draw(
                    context,
                    source_plane,
                    assets,
                    skill,
                    now,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::LifeSkill => {
            if let Some(life_skill) = view.life_skill.as_ref() {
                let runtime = &mut *runtime;
                super::super::life_skill::window::draw_with_v3(
                    context,
                    source_plane,
                    assets,
                    world,
                    life_skill,
                    &mut runtime.craft_effect,
                    now,
                    Some(&mut runtime.v3_hud),
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::Task | crate::ui::WindowId::TaskQuery => {
            super::super::tasks::draw(
                context,
                source_plane,
                assets,
                window,
                (window == crate::ui::WindowId::Task)
                    .then_some(view.task.as_ref())
                    .flatten(),
                (window == crate::ui::WindowId::TaskQuery)
                    .then_some(view.task_query.as_ref())
                    .flatten(),
                xlqy_core::wayfinding::places::Here {
                    map: &world.char.map,
                    pos: (world.char.x as f32, world.char.y as f32),
                },
                &mut runtime.interactive_rects,
                events,
                trace,
            );
        }
        crate::ui::WindowId::Trade => {
            if let Some(trade) = &view.trade {
                super::super::trade::draw(
                    context,
                    source_plane,
                    assets,
                    world,
                    trade,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::Nearby
        | crate::ui::WindowId::UserData
        | crate::ui::WindowId::Team
        | crate::ui::WindowId::Friend => super::super::social::draw(
            context,
            source_plane,
            assets,
            window,
            view,
            world,
            &mut runtime.interactive_rects,
            events,
            trace,
        ),
        crate::ui::WindowId::Guild => super::super::guild::draw(
            context,
            source_plane,
            view.guild.as_ref(),
            None,
            None,
            &mut runtime.interactive_rects,
            events,
            trace,
        ),
        crate::ui::WindowId::Assistant => {
            if let Some(assistant) = &view.assistant {
                super::super::assistant::draw(
                    context,
                    source_plane,
                    world,
                    assistant,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::TopTen => {
            if let Some(ranking) = &view.ranking {
                super::super::ranking::draw(
                    context,
                    source_plane,
                    assets,
                    ranking,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::PlayerLog => super::super::player_log::draw(
            context,
            source_plane,
            assets,
            view.player_log.as_ref(),
            &mut runtime.interactive_rects,
            events,
            trace,
        ),
        crate::ui::WindowId::DailyPanel => {
            let daily = xlqy_core::daily_panel::project(model, world, npc_placements);
            super::super::daily_panel::draw(context, source_plane, &daily, &mut runtime.interactive_rects, events, trace);
        }
        crate::ui::WindowId::Mailbox => {
            super::super::mailbox::draw(context, source_plane, view.mailbox.as_ref(), &mut runtime.interactive_rects, events, trace);
        }
        crate::ui::WindowId::Chat => {
            super::super::chat_popup::draw(context, source_plane, world, model, &mut runtime.interactive_rects, events, trace);
        }
        crate::ui::WindowId::Feedback => {
            let size = context.input(|input| input.viewport_rect().size() * input.pixels_per_point());
            let details = crate::runtime::client_facts::describe(model, (size.x as u32, size.y as u32));
            super::super::feedback::draw(context, source_plane, (view.feedback.as_ref(), &details), &mut runtime.interactive_rects, events, trace);
        }
        crate::ui::WindowId::System => {
            if let Some(system) = view.system.as_ref() {
                super::super::system::draw(
                    context,
                    source_plane,
                    system,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::Storage => {
            if let Some(storage) = view.storage.as_ref() {
                super::super::storage::draw(
                    context,
                    source_plane,
                    assets,
                    world,
                    storage,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::NpcSearch => {
            if let Some(npc_search) = npc_search {
                super::super::npc_search::draw(
                    context,
                    source_plane,
                    assets,
                    npc_search,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::Shop => {
            if let Some(shop) = view.shop.as_ref() {
                super::super::shop::draw(
                    context,
                    source_plane,
                    assets,
                    shop,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::VendingSeller => {
            if let Some(vending) = view.vending_seller.as_ref() {
                super::super::vending::draw_seller(
                    context,
                    source_plane,
                    assets,
                    world,
                    vending,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::VendingBuyer => {
            if let Some(vending) = view.vending_buyer.as_ref() {
                super::super::vending::draw_buyer(
                    context,
                    source_plane,
                    assets,
                    world,
                    vending,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::VendingMessages => {
            if let Some(messages) = view.vending_messages.as_ref() {
                super::super::vending::draw_messages(
                    context,
                    source_plane,
                    assets,
                    messages,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        crate::ui::WindowId::ActivityHub => {
            if let Some(hub) = view.activity_hub.as_ref() {
                let rt = &mut *runtime;
                super::super::activity_hub::draw_with_v3(
                    context,
                    source_plane,
                    hub,
                    now,
                    Some(&mut rt.v3_hud),
                    &mut rt.interactive_rects,
                    events,
                    trace,
                );
            }
        }
    }
}

#[cfg(test)]
mod guide_tests;
