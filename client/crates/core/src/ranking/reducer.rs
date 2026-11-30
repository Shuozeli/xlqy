use super::RankingEvent;
use crate::{ServerAction, UiModel, WindowId};

pub(crate) fn opened(model: &mut UiModel, out: &mut Vec<ServerAction>) {
    if model.is_open(WindowId::TopTen) {
        if let Some(category) = model.ranking.select(model.ranking.selected) {
            out.push(ServerAction::RequestRanking(category));
        }
    }
}

pub(crate) fn reduce_event(model: &mut UiModel, event: RankingEvent) -> Vec<ServerAction> {
    match event {
        RankingEvent::SelectCategory(category) if model.is_open(WindowId::TopTen) => {
            return model
                .ranking
                .select(category)
                .map(ServerAction::RequestRanking)
                .into_iter()
                .collect();
        }
        RankingEvent::SelectRow(index) if model.is_open(WindowId::TopTen) => {
            if let Some(name) = model.ranking.select_row(index) {
                model.chat_target = name;
            }
        }
        RankingEvent::Received { category, rows } => {
            if let Err(reason) = model.ranking.receive(category, rows) {
                model.ranking.failed(category);
                model.chat_notice = Some(reason.into());
            }
        }
        RankingEvent::ScrollCategories(line) if model.is_open(WindowId::TopTen) => {
            model.ranking.category_scroll = line.min(super::RankingCategory::ALL.len());
        }
        RankingEvent::ScrollRows(line) if model.is_open(WindowId::TopTen) => {
            model.ranking.row_scroll = line.min(model.ranking.view().rows.len());
        }
        RankingEvent::Failed(category) => {
            for candidate in super::RankingCategory::ALL {
                if category.is_none() || category == Some(candidate) {
                    model.ranking.failed(candidate);
                }
            }
            model.chat_notice = Some(crate::tr!("排行榜加载失败，请重新选择榜单").into());
        }
        RankingEvent::Reset => {
            model.ranking = Default::default();
            model.win_mut(WindowId::TopTen).set_open(false);
            model.z_order.retain(|id| *id != WindowId::TopTen);
        }
        _ => {}
    }
    Vec::new()
}
