//! XLQY's command table on the engine's registry
//! ([`engine_session::commands`]): every `C2sMsg` the server decodes, the
//! session phases it is accepted in, where it will run once state has owners
//! (design stage 3b), and which of the server's entry points handles it.
//!
//! The connection's loops route each decoded command through this table's
//! gate (`engine_session::lobby::gate`). A command outside its phases, or
//! one that is not registered, closes the connection (see `COMMANDS`); `C2sMsg::NAMES` must all be registered
//! (tested), so a new protocol message cannot be forgotten here.

use std::sync::LazyLock;

use engine_session::commands::{Domain, OutOfPhase, Phases, Registry};

/// Which of the server's entry points handles a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handler {
    /// `ws::latency_probe`: answered in every phase.
    Ping,
    /// Forget a remembered login, in every phase: the client sends it on
    /// its open game socket when there is one.
    RevokeResume,
    /// `session::login_step`: password login, registration, resume.
    Login,
    /// `session::handle_authenticated_lobby`: choose, create, delete.
    Lobby,
    /// `ws::set_locale`.
    Locale,
    /// `ws::resource_requests`: map and path data.
    Resource,
    /// The 操作日志 page (`session::loop_hooks`).
    PlayerLog,
    /// The in-world game handlers (`session::handle_authenticated_msg`).
    World,
}

const LOGIN: Phases = Phases::LOGIN;
const LOBBY: Phases = Phases::CHARACTER_SELECT;
const WORLD: Phases = Phases::IN_WORLD;
const ANY: Phases = Phases::LOGIN
    .or(Phases::CHARACTER_SELECT)
    .or(Phases::IN_WORLD);

/// `(command, phases, domain, handler)` for every command that is not an
/// in-world game command.
const SESSION_COMMANDS: &[(&str, Phases, Domain, Handler)] = &[
    ("Ping", ANY, Domain::Connection, Handler::Ping),
    (
        "RevokeResume",
        ANY,
        Domain::Connection,
        Handler::RevokeResume,
    ),
    ("Login", LOGIN, Domain::Connection, Handler::Login),
    ("Register", LOGIN, Domain::Connection, Handler::Login),
    ("Resume", LOGIN, Domain::Connection, Handler::Login),
    ("SelectChar", LOBBY, Domain::Connection, Handler::Lobby),
    ("CreateChar", LOBBY, Domain::Connection, Handler::Lobby),
    ("DeleteChar", LOBBY, Domain::Connection, Handler::Lobby),
    ("SetLocale", WORLD, Domain::Connection, Handler::Locale),
    ("MapRequest", WORLD, Domain::Connection, Handler::Resource),
    ("PathRequest", WORLD, Domain::Connection, Handler::Resource),
    ("Feedback", WORLD, Domain::Connection, Handler::Resource),
    ("PlayerLogRequest", WORLD, Domain::Map, Handler::PlayerLog),
];

/// In-world game commands that change or read state shared across maps:
/// social relations, guilds, parties, chat routing and rankings.
const REALM_COMMANDS: &[&str] = &[
    "Chat",
    "FriendAdd",
    "FriendRemove",
    "FriendInspect",
    "FriendDecision",
    "FriendRelationSet",
    "TeamInvite",
    "TeamAccept",
    "TeamLeave",
    "TeamKick",
    "TeamControl",
    "GuildInspect",
    "GuildCreate",
    "GuildApply",
    "GuildApplicationDecision",
    "GuildInvite",
    "GuildInvitationDecision",
    "GuildPublishNotice",
    "GuildDeleteNotice",
    "GuildAssignRank",
    "GuildAssignTitle",
    "GuildLeave",
    "GuildKick",
    "GuildTransferMaster",
    "GuildDissolve",
    "GuildDonate",
    "Marry",
    "MarryAccept",
    "Divorce",
    "TopTenRequest",
];

/// In-world game commands that run with the player's map: movement, combat,
/// items, NPCs, tasks, trade and stalls (both sides share a map and a
/// screen), the assistant, and the player's own records.
const MAP_COMMANDS: &[&str] = &[
    "AssistantSnapshotRequest",
    "AssistantStatisticsRefresh",
    "AssistantStatisticsClear",
    "AssistantStatisticsImport",
    "CompanionAttack",
    "CompanionMove",
    "CombatObject",
    "WelfareRequest",
    "MailboxRequest",
    "V3Action",
    "AfkRequest",
    "Jump",
    "EquipmentUpgrade",
    "EquipmentRefine",
    "EquipmentInlay",
    "EquipmentRecycle",
    "Run",
    "Move",
    "Stand",
    "Sit",
    "SetMount",
    "MoveCommand",
    "Revive",
    "Attack",
    "ForcedAttack",
    "DebugActorBars",
    "DebugSkillFixture",
    "AssistantStart",
    "AssistantStop",
    "AssistantUpdateConfig",
    "AssistantExchange",
    "UseSkill",
    "SkillCommand",
    "Pickup",
    "TalkToNpc",
    "ResourceAction",
    "QuestAction",
    "DialogueResponse",
    "ScreenFadeComplete",
    "TaskCommand",
    "QuestionCommand",
    "Equip",
    "Unequip",
    "UseItem",
    "MoveItem",
    "SortBag",
    "StoreBatch",
    "SplitItem",
    "DropItem",
    "OpenShop",
    "BuyItem",
    "SellItem",
    "TransferStoreGold",
    "DiscardGold",
    "ItemService",
    "ItemCommand",
    "VendingCommand",
    "BuyVendingItem",
    "TradeCommand",
    "Craft",
    "CraftPrompt",
    "AllocStat",
    "UsePortal",
    "SetPortrait",
    "Duel",
    "SetPkMode",
    "Ascend",
];

/// In-world commands about the connection itself.
const CONNECTION_WORLD_COMMANDS: &[&str] = &["Quit"];

/// XLQY's command table.
pub(crate) static COMMANDS: LazyLock<Registry<Handler>> = LazyLock::new(|| {
    let mut registry = Registry::new();
    // A command outside its phases, or one nobody registered, closes the
    // connection (stage 2c-2). Every client gates its sends by phase (the
    // Bevy client since its send gate, the phone and web companion clients
    // on their current connection's world), and clients from before that
    // are refused at login (`LOGIN_VERSION` 4).
    registry.out_of_phase(OutOfPhase::Disconnect);
    for &(name, phases, domain, handler) in SESSION_COMMANDS {
        registry.register(name, phases, domain, handler);
    }
    for (names, domain) in [
        (REALM_COMMANDS, Domain::Realm),
        (MAP_COMMANDS, Domain::Map),
        (CONNECTION_WORLD_COMMANDS, Domain::Connection),
    ] {
        for &name in names {
            registry.register(name, WORLD, domain, Handler::World);
        }
    }
    registry
});

#[cfg(test)]
mod tests {
    use super::*;
    use engine_session::commands::{Phase, Route};
    use xlqy3_shared::models::C2sMsg;

    fn handler(name: &str, phase: Phase) -> Option<Handler> {
        match COMMANDS.route(name, phase) {
            Route::Run(entry) => Some(entry.handler),
            Route::WrongPhase { .. } | Route::Unregistered => None,
        }
    }

    #[test]
    fn every_decoded_command_is_registered() {
        // Arrange
        let all = C2sMsg::NAMES;

        // Act
        let missing = COMMANDS.missing(&all);

        // Assert
        assert!(missing.is_empty(), "unregistered commands: {missing:?}");
        assert_eq!(
            COMMANDS.len(),
            all.len(),
            "a registered name is not a C2sMsg"
        );
    }

    /// 批量使用 is `UseItem` with a quantity; an unregistered name would
    /// close the player's connection.
    #[test]
    fn using_many_of_an_item_is_accepted_in_the_world() {
        // Arrange
        let command = C2sMsg::UseItemMany {
            container: xlqy3_shared::models::ItemContainer::Bag,
            slot: 3,
            quantity: 20,
        };

        // Act
        let handler = handler(command.name(), Phase::InWorld);

        // Assert
        assert_eq!(handler, Some(Handler::World));
    }

    #[test]
    fn a_command_outside_its_phase_closes_the_connection() {
        // Arrange
        use engine_session::lobby::{gate, Gate};

        // Act
        let gates = [
            gate(&COMMANDS, "Chat", Phase::Login),
            gate(&COMMANDS, "Chat", Phase::CharacterSelect),
            gate(&COMMANDS, "SelectChar", Phase::InWorld),
            gate(&COMMANDS, "Chat", Phase::InWorld),
        ];

        // Assert
        assert_eq!(
            gates,
            [
                Gate::Disconnect,
                Gate::Disconnect,
                Gate::Disconnect,
                Gate::Run(Handler::World)
            ]
        );
    }

    #[test]
    fn a_ping_is_answered_in_every_phase() {
        // Arrange
        let phases = [Phase::Login, Phase::CharacterSelect, Phase::InWorld];

        // Act
        let handlers = phases.map(|phase| handler("Ping", phase));

        // Assert
        assert_eq!(handlers, [Some(Handler::Ping); 3]);
    }

    #[test]
    fn login_and_lobby_commands_are_ignored_in_the_world() {
        // Arrange
        let pre_world = [
            "Login",
            "Register",
            "Resume",
            "SelectChar",
            "CreateChar",
            "DeleteChar",
        ];

        // Act
        let in_world: Vec<Option<Handler>> = pre_world
            .iter()
            .map(|name| handler(name, Phase::InWorld))
            .collect();

        // Assert
        assert!(in_world.iter().all(Option::is_none), "{in_world:?}");
    }

    #[test]
    fn forgetting_a_remembered_login_is_answered_in_every_phase() {
        // Arrange: the client sends it on its open game socket when there is
        // one (切换账号, or unticking 记住登录状态 in game).
        let phases = [Phase::Login, Phase::CharacterSelect, Phase::InWorld];

        // Act
        let handlers = phases.map(|phase| handler("RevokeResume", phase));

        // Assert
        assert_eq!(handlers, [Some(Handler::RevokeResume); 3]);
    }

    #[test]
    fn game_commands_are_ignored_before_a_character_is_chosen() {
        // Arrange
        let game = ["Move", "Chat", "UseSkill", "SetLocale", "Quit"];

        // Act
        let before: Vec<Option<Handler>> = game
            .iter()
            .flat_map(|name| {
                [
                    handler(name, Phase::Login),
                    handler(name, Phase::CharacterSelect),
                ]
            })
            .collect();

        // Assert
        assert!(before.iter().all(Option::is_none), "{before:?}");
    }

    #[test]
    fn guild_commands_run_in_the_realm_and_movement_with_the_map() {
        // Arrange
        let names = ["GuildCreate", "Move", "Ping"];

        // Act
        let domains = names.map(|name| COMMANDS.get(name).map(|entry| entry.domain));

        // Assert
        assert_eq!(
            domains,
            [
                Some(Domain::Realm),
                Some(Domain::Map),
                Some(Domain::Connection)
            ]
        );
    }
}
