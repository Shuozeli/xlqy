use super::super::pose::{Port, PoseRequest};
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState};

pub(super) struct FakePort {
    pub player: PlayerState,
    pub commands: Vec<C2sMsg>,
    pub accept: bool,
    pub fail: bool,
    pub die: bool,
}
impl Default for FakePort {
    fn default() -> Self {
        Self {
            player: PlayerState {
                actor: xlqy3_shared::models::ActorState {
                    entity_state: EntityState::Stand,
                    ..Default::default()
                },
                ..Default::default()
            },
            commands: vec![],
            accept: true,
            fail: false,
            die: false,
        }
    }
}

impl Port for FakePort {
    fn player(&self) -> &PlayerState {
        &self.player
    }
    async fn execute(&mut self, command: C2sMsg) -> anyhow::Result<()> {
        self.commands.push(command.clone());
        anyhow::ensure!(!self.fail, "injected transport failure");
        if self.die {
            self.player.actor.dead = true;
        }
        if self.accept {
            match command {
                C2sMsg::Stand { .. } => {
                    self.player.actor.entity_state = EntityState::Stand;
                    self.player.motion.move_running = false;
                }
                C2sMsg::SetMount { mounted: false } => self.player.mount_active = false,
                C2sMsg::Sit => self.player.actor.entity_state = EntityState::Sit,
                _ => panic!("unexpected pose command"),
            }
        }
        Ok(())
    }
}

pub(super) fn requesting(request: PoseRequest) -> FakePort {
    let mut port = FakePort::default();
    match request {
        PoseRequest::Stand => {
            port.player.actor.entity_state = EntityState::Run;
            port.player.motion.move_running = true;
        }
        PoseRequest::Dismount => {
            port.player.mount_active = true;
            port.player.derived.mount_id = 1;
            port.player.inventory.equip[8] = Some(Default::default());
        }
        PoseRequest::Sit => {}
    }
    port
}
