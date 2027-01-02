//! Use the same authoritative recommendations and land scroll as the other clients.
use crate::WebClient;
use xlqy_app::ClientCommand;
use xlqy_core::v3_ui::V3ActionRequest;

impl WebClient {
    pub(crate) fn request_guide(&mut self) {
        self.send_command(&ClientCommand::V3(V3ActionRequest::Status));
    }

    pub(crate) fn receive_guide_frame(&mut self, frame: &[u8]) {
        self.game.v3 = xlqy_wire::decode_v3_frame(frame);
        if self.game.v3.is_none() {
            self.rejected_frames += 1;
            self.game.notice(xlqy_core::tr!("地图信息读取失败，请刷新"));
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn travel_by_scroll(&mut self, name: String) {
        // The list may have been replaced since it was drawn. Never select by row.
        let listed = self.game.v3.as_ref().is_some_and(|state| {
            state
                .map_recommendations
                .iter()
                .any(|row| row.land_scroll_selectable && !name.is_empty() && row.map_name == name)
        });
        if !listed || self.assistant_running() {
            self.game.notice(if !listed {
                xlqy_core::tr!("该地图无法直接传送，请刷新地图列表")
            } else {
                xlqy_core::tr!("挂机中，请先停止挂机再前往")
            });
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        self.stop_travel();
        self.send_command(&ClientCommand::V3(V3ActionRequest::LandScrollTravel(name)));
    }
}
