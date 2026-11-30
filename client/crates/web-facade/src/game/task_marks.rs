//! ! / ? over task NPCs: the server's complete `S2cNpcTaskMarks` list of the
//! current map (source `KmTaskLog::NpcCanTask` / `VIPFlag`). The text client
//! shows the mark next to the NPC name in its NPC lists.

use crate::WebClient;

impl WebClient {
    /// An NPC mark frame (`frame` is size-prefixed).
    pub(crate) fn receive_npc_task_marks_frame(&mut self, frame: &[u8]) {
        let Some(marks) = xlqy_wire::decode_npc_task_marks_frame(frame) else {
            self.rejected_frames += 1;
            return;
        };
        self.game.task_marks = marks;
        self.revision = self.revision.wrapping_add(1);
    }

    /// `!`, `?` or empty for an NPC name on the character's current map.
    pub(crate) fn task_mark_text(&self, npc: &str) -> String {
        let Some(world) = self.world() else {
            return String::new();
        };
        self.game
            .task_marks
            .mark(&world.char.map, npc)
            .map_or_else(String::new, |kind| kind.text().to_owned())
    }
}
