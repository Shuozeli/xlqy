use crate::{
    ReferenceCatalogue, ResolvedWorldReport, TestWorld, ValidationErrors, ValidationIssue,
    BAG_SLOT_COUNT, QUICK_ITEM_SLOT_COUNT, STORE_SLOT_COUNT, TEST_WORLD_FORMAT,
};
use std::collections::{BTreeMap, BTreeSet};

/// Source account buffer limit: `LoginMain::IsValidName` accepts at most 30
/// bytes (GameMain.cpp:1202, LoginMain.cpp:297,305; parity review item S6).
pub const SOURCE_ACCOUNT_MAX_BYTES: usize = 30;
/// The original login edit box accepts at most 30 password characters.
pub const SOURCE_PASSWORD_MAX_CHARS: usize = 30;

/// Why the production login would refuse `account`, mirroring the server's
/// `db::validate_credentials` after `strlwr`: only lowercase ASCII letters,
/// digits and `. @ # - _`, 1..=30 bytes. Seeded ids must already be in that
/// normalized form, or the login name would not match the seeded account.
pub fn source_account_id_problem(account: &str) -> Option<&'static str> {
    if account.is_empty() {
        return Some("account id must not be empty");
    }
    if account.len() > SOURCE_ACCOUNT_MAX_BYTES {
        return Some("account id exceeds the source 30-byte account buffer");
    }
    let allowed = |b: u8| {
        b.is_ascii_lowercase()
            || b.is_ascii_digit()
            || matches!(b, b'.' | b'@' | b'#' | b'-' | b'_')
    };
    if !account.bytes().all(allowed) {
        return Some("account id may only use lowercase a-z, 0-9 and . @ # - _");
    }
    None
}

/// Why the production login would refuse `password` (1..=30 characters, no
/// control characters), mirroring the server's `db::validate_credentials`.
pub fn source_password_problem(password: &str) -> Option<&'static str> {
    let length = password.chars().count();
    if length == 0 {
        return Some("password must not be empty");
    }
    if length > SOURCE_PASSWORD_MAX_CHARS {
        return Some("password exceeds the source 30-character limit");
    }
    if password.chars().any(char::is_control) {
        return Some("password must not contain control characters");
    }
    None
}

impl TestWorld {
    pub fn resolve(
        &self,
        catalogue: &impl ReferenceCatalogue,
    ) -> Result<ResolvedWorldReport, ValidationErrors> {
        let mut validator = Validator::new(catalogue);
        validator.validate(self);
        if validator.issues.is_empty() {
            Ok(ResolvedWorldReport::from_world(self))
        } else {
            Err(ValidationErrors(validator.issues))
        }
    }
}

struct Validator<'a, C> {
    catalogue: &'a C,
    issues: Vec<ValidationIssue>,
}

impl<'a, C: ReferenceCatalogue> Validator<'a, C> {
    fn new(catalogue: &'a C) -> Self {
        Self {
            catalogue,
            issues: Vec::new(),
        }
    }

    fn issue(&mut self, code: &'static str, path: impl Into<String>, message: impl Into<String>) {
        self.issues.push(ValidationIssue {
            code,
            path: path.into(),
            message: message.into(),
        });
    }

    fn validate(&mut self, world: &TestWorld) {
        if world.format != TEST_WORLD_FORMAT {
            self.issue(
                "world.format",
                "format",
                format!("expected {TEST_WORLD_FORMAT:?}, got {:?}", world.format),
            );
        }
        if world.id.trim().is_empty() {
            self.issue("world.id.empty", "id", "world id must not be empty");
        }
        if world.accounts.is_empty() {
            self.issue(
                "world.accounts.empty",
                "accounts",
                "at least one account is required",
            );
        }

        let mut account_ids = BTreeSet::new();
        let mut character_ids = BTreeSet::new();
        let mut character_names = BTreeSet::new();
        let mut professions = BTreeMap::new();

        for (account_index, account) in world.accounts.iter().enumerate() {
            let account_path = format!("accounts[{account_index}]");
            if account.id.trim().is_empty() {
                self.issue(
                    "account.id.empty",
                    format!("{account_path}.id"),
                    "account handle must not be empty",
                );
            } else if !account_ids.insert(account.id.as_str()) {
                self.issue(
                    "account.id.duplicate",
                    format!("{account_path}.id"),
                    format!("duplicate account handle {:?}", account.id),
                );
            }
            if let Some(problem) = source_account_id_problem(&account.id) {
                if !account.id.trim().is_empty() {
                    self.issue(
                        "account.id.source_invalid",
                        format!("{account_path}.id"),
                        format!("{:?}: {problem}", account.id),
                    );
                }
            }
            if account.characters.is_empty() {
                self.issue(
                    "account.characters.empty",
                    format!("{account_path}.characters"),
                    "an account must declare at least one character",
                );
            }
            if let crate::PasswordSeed::Environment { variable } = &account.password {
                if variable.trim().is_empty() {
                    self.issue(
                        "account.password.environment.empty",
                        format!("{account_path}.password.variable"),
                        "environment credential variable must not be empty",
                    );
                }
            }

            for (character_index, character) in account.characters.iter().enumerate() {
                let path = format!("{account_path}.characters[{character_index}]");
                if character.id.trim().is_empty() {
                    self.issue(
                        "character.id.empty",
                        format!("{path}.id"),
                        "character handle must not be empty",
                    );
                } else if !character_ids.insert(character.id.as_str()) {
                    self.issue(
                        "character.id.duplicate",
                        format!("{path}.id"),
                        format!("duplicate character handle {:?}", character.id),
                    );
                }
                if character.name.trim().is_empty() {
                    self.issue(
                        "character.name.empty",
                        format!("{path}.name"),
                        "character name must not be empty",
                    );
                } else if !character_names.insert(character.name.as_str()) {
                    self.issue(
                        "character.name.duplicate",
                        format!("{path}.name"),
                        format!("duplicate character name {:?}", character.name),
                    );
                }
                professions.insert(character.id.as_str(), character.profession);
                if character.level == 0 {
                    self.issue(
                        "character.level.zero",
                        format!("{path}.level"),
                        "character level must be at least 1",
                    );
                }
                if character.ascension > 5 {
                    self.issue(
                        "character.ascension.range",
                        format!("{path}.ascension"),
                        "ascension must be between 0 and 5",
                    );
                }
                for (field, value) in [
                    ("strength", character.attributes.strength),
                    ("celerity", character.attributes.celerity),
                    ("body", character.attributes.body),
                    ("soul", character.attributes.soul),
                    ("base_points", character.attributes.base_points),
                    ("fight_points", character.attributes.fight_points),
                    ("life_skill_points", character.attributes.life_skill_points),
                ] {
                    if value.is_some_and(|value| value < 0) {
                        self.issue(
                            "character.attribute.negative",
                            format!("{path}.attributes.{field}"),
                            "attribute values must not be negative",
                        );
                    }
                }
                if character.fame < 0 {
                    self.issue(
                        "character.fame.negative",
                        format!("{path}.fame"),
                        "fame must not be negative",
                    );
                }
                if character.experience < 0 {
                    self.issue(
                        "character.experience.negative",
                        format!("{path}.experience"),
                        "experience must not be negative",
                    );
                }
                if character.numen < 0 {
                    self.issue(
                        "character.numen.negative",
                        format!("{path}.numen"),
                        "numen must not be negative",
                    );
                }
                for (field, value) in [
                    ("treasure_points", character.currencies.treasure_points),
                    ("quest_points", character.currencies.quest_points),
                ] {
                    if value.is_some_and(|value| value < 0) {
                        self.issue(
                            "character.currency.negative",
                            format!("{path}.currencies.{field}"),
                            "currency must not be negative",
                        );
                    }
                }
                self.validate_location(character, &path);
                self.validate_items(character, &path);
                self.validate_skills(character, &path);
                let mut friend_names = BTreeSet::new();
                if character.friends.len() > 100 {
                    self.issue(
                        "character.friend.limit",
                        format!("{path}.friends"),
                        "ordinary friend list must contain at most 100 rows",
                    );
                }
                for (index, friend) in character.friends.iter().enumerate() {
                    let friend_path = format!("{path}.friends[{index}].name");
                    if friend.name.trim().is_empty() {
                        self.issue(
                            "character.friend.name.empty",
                            friend_path,
                            "friend name must not be empty",
                        );
                    } else if friend.name == character.name {
                        self.issue(
                            "character.friend.self",
                            friend_path,
                            "character cannot be their own friend",
                        );
                    } else if !friend_names.insert(friend.name.as_str()) {
                        self.issue(
                            "character.friend.duplicate",
                            friend_path,
                            format!("duplicate friend {:?}", friend.name),
                        );
                    }
                }
                let mut task_ids = BTreeSet::new();
                for (section, values) in &character.tasks.source_values {
                    let section_path = format!("{path}.tasks.source_values.{section}");
                    if section.trim().is_empty() {
                        self.issue(
                            "character.task.source-section.empty",
                            &section_path,
                            "source task-value section must not be empty",
                        );
                    }
                    if matches!(section.as_str(), "任务变量" | "任务记录" | "杀怪记录")
                    {
                        self.issue(
                            "character.task.source-section.canonical",
                            &section_path,
                            "canonical source task sections must use their dedicated declarations",
                        );
                    }
                    for key in values.keys() {
                        if key.trim().is_empty() {
                            self.issue(
                                "character.task.source-key.empty",
                                format!("{section_path}.{key}"),
                                "source task-value key must not be empty",
                            );
                        }
                    }
                }
                for (index, task) in character.tasks.active.iter().enumerate() {
                    let task_path = format!("{path}.tasks.active[{index}]");
                    if task.id.trim().is_empty() {
                        self.issue(
                            "character.task.id.empty",
                            format!("{task_path}.id"),
                            "active task id must not be empty",
                        );
                    } else if !task_ids.insert(task.id.as_str()) {
                        self.issue(
                            "character.task.id.duplicate",
                            format!("{task_path}.id"),
                            format!("duplicate active task {:?}", task.id),
                        );
                    }
                    if task.step < 0 {
                        self.issue(
                            "character.task.step.negative",
                            format!("{task_path}.step"),
                            "active task step must not be negative",
                        );
                    }
                }
            }
        }

        self.validate_guilds(world, &character_ids, &professions);
    }

    fn validate_location(&mut self, character: &crate::CharacterSeed, path: &str) {
        self.validate_location_seed(&character.location, &format!("{path}.location"));
        if let Some(return_location) = &character.return_location {
            self.validate_location_seed(return_location, &format!("{path}.return_location"));
        }
    }

    fn validate_location_seed(&mut self, location: &crate::LocationSeed, location_path: &str) {
        if !self.catalogue.map_exists(&location.map) {
            self.issue(
                "character.location.map.unknown",
                format!("{location_path}.map"),
                format!("unknown map {:?}", location.map),
            );
        } else if !self
            .catalogue
            .position_is_valid(&location.map, location.x, location.y)
        {
            self.issue(
                "character.location.blocked",
                location_path.to_string(),
                "spawn position is outside the valid/passable map area",
            );
        }
    }

    fn validate_items(&mut self, character: &crate::CharacterSeed, path: &str) {
        let mut equipment_slots = BTreeSet::new();
        for (index, equipment) in character.equipment.iter().enumerate() {
            let item_path = format!("{path}.equipment[{index}]");
            if !equipment_slots.insert(equipment.slot) {
                self.issue(
                    "character.equipment.slot.duplicate",
                    format!("{item_path}.slot"),
                    format!(
                        "equipment slot {:?} is occupied more than once",
                        equipment.slot
                    ),
                );
            }
            if equipment.quantity == 0 {
                self.issue(
                    "character.item.quantity.zero",
                    format!("{item_path}.quantity"),
                    "item quantity must be positive",
                );
            }
            match self.catalogue.item(&equipment.item) {
                None => self.issue(
                    "character.item.unknown",
                    format!("{item_path}.item"),
                    format!("unknown item {:?}", equipment.item),
                ),
                Some(reference) => {
                    if !reference.allowed_equipment_slots.contains(&equipment.slot) {
                        self.issue(
                            "character.equipment.slot.incompatible",
                            format!("{item_path}.slot"),
                            format!("item {:?} cannot occupy this slot", equipment.item),
                        );
                    }
                    if equipment.quantity > reference.max_stack {
                        self.issue(
                            "character.item.quantity.limit",
                            format!("{item_path}.quantity"),
                            format!("quantity exceeds catalogue maximum {}", reference.max_stack),
                        );
                    }
                }
            }
        }

        let mut bag_slots = BTreeSet::new();
        for (index, item) in character.bag.iter().enumerate() {
            let item_path = format!("{path}.bag[{index}]");
            if item.slot >= BAG_SLOT_COUNT {
                self.issue(
                    "character.bag.slot.range",
                    format!("{item_path}.slot"),
                    format!("bag slot must be below {BAG_SLOT_COUNT}"),
                );
            } else if !bag_slots.insert(item.slot) {
                self.issue(
                    "character.bag.slot.duplicate",
                    format!("{item_path}.slot"),
                    format!("bag slot {} is occupied more than once", item.slot),
                );
            }
            if item.quantity == 0 {
                self.issue(
                    "character.item.quantity.zero",
                    format!("{item_path}.quantity"),
                    "item quantity must be positive",
                );
            }
            match self.catalogue.item(&item.item) {
                None => self.issue(
                    "character.item.unknown",
                    format!("{item_path}.item"),
                    format!("unknown item {:?}", item.item),
                ),
                Some(reference) if item.quantity > reference.max_stack => self.issue(
                    "character.item.quantity.limit",
                    format!("{item_path}.quantity"),
                    format!("quantity exceeds catalogue maximum {}", reference.max_stack),
                ),
                Some(_) => {}
            }
        }
        let mut quick_item_slots = BTreeSet::new();
        for (index, item) in character.quick_items.iter().enumerate() {
            let item_path = format!("{path}.quick_items[{index}]");
            if item.slot >= QUICK_ITEM_SLOT_COUNT {
                self.issue(
                    "character.quick-item.slot.range",
                    format!("{item_path}.slot"),
                    format!("quick item slot must be below {QUICK_ITEM_SLOT_COUNT}"),
                );
            } else if !quick_item_slots.insert(item.slot) {
                self.issue(
                    "character.quick-item.slot.duplicate",
                    format!("{item_path}.slot"),
                    format!("quick item slot {} is occupied more than once", item.slot),
                );
            }
            if item.quantity == 0 {
                self.issue(
                    "character.item.quantity.zero",
                    format!("{item_path}.quantity"),
                    "item quantity must be positive",
                );
            }
            match self.catalogue.item(&item.item) {
                None => self.issue(
                    "character.item.unknown",
                    format!("{item_path}.item"),
                    format!("unknown item {:?}", item.item),
                ),
                Some(reference) if item.quantity > reference.max_stack => self.issue(
                    "character.item.quantity.limit",
                    format!("{item_path}.quantity"),
                    format!("quantity exceeds catalogue maximum {}", reference.max_stack),
                ),
                Some(_) => {}
            }
        }
        for (index, range) in character.bag_ranges.iter().enumerate() {
            let range_path = format!("{path}.bag_ranges[{index}]");
            if range.first_slot > range.last_slot {
                self.issue(
                    "character.bag.range.order",
                    range_path.clone(),
                    "first_slot must not exceed last_slot",
                );
                continue;
            }
            if range.last_slot >= BAG_SLOT_COUNT {
                self.issue(
                    "character.bag.range.limit",
                    format!("{range_path}.last_slot"),
                    format!("bag range must end below {BAG_SLOT_COUNT}"),
                );
            }
            let bounded_last = range.last_slot.min(BAG_SLOT_COUNT - 1);
            for slot in range.first_slot..=bounded_last {
                if !bag_slots.insert(slot) {
                    self.issue(
                        "character.bag.slot.duplicate",
                        range_path.clone(),
                        format!("bag slot {slot} is occupied more than once"),
                    );
                }
            }
            if range.quantity == 0 {
                self.issue(
                    "character.item.quantity.zero",
                    format!("{range_path}.quantity"),
                    "item quantity must be positive",
                );
            }
            match self.catalogue.item(&range.item) {
                None => self.issue(
                    "character.item.unknown",
                    format!("{range_path}.item"),
                    format!("unknown item {:?}", range.item),
                ),
                Some(reference) if range.quantity > reference.max_stack => self.issue(
                    "character.item.quantity.limit",
                    format!("{range_path}.quantity"),
                    format!("quantity exceeds catalogue maximum {}", reference.max_stack),
                ),
                Some(_) => {}
            }
        }

        let mut store_slots = BTreeSet::new();
        for (index, item) in character.store.iter().enumerate() {
            let item_path = format!("{path}.store[{index}]");
            if item.slot >= STORE_SLOT_COUNT {
                self.issue(
                    "character.store.slot.range",
                    format!("{item_path}.slot"),
                    format!("store slot must be below {STORE_SLOT_COUNT}"),
                );
            } else if !store_slots.insert(item.slot) {
                self.issue(
                    "character.store.slot.duplicate",
                    format!("{item_path}.slot"),
                    format!("store slot {} is occupied more than once", item.slot),
                );
            }
            if item.quantity == 0 {
                self.issue(
                    "character.item.quantity.zero",
                    format!("{item_path}.quantity"),
                    "item quantity must be positive",
                );
            }
            match self.catalogue.item(&item.item) {
                None => self.issue(
                    "character.item.unknown",
                    format!("{item_path}.item"),
                    format!("unknown item {:?}", item.item),
                ),
                Some(reference) if item.quantity > reference.max_stack => self.issue(
                    "character.item.quantity.limit",
                    format!("{item_path}.quantity"),
                    format!("quantity exceeds catalogue maximum {}", reference.max_stack),
                ),
                Some(_) => {}
            }
        }
    }

    fn validate_skills(&mut self, character: &crate::CharacterSeed, path: &str) {
        let mut skills = BTreeSet::new();
        for (index, skill) in character.skills.iter().enumerate() {
            let skill_path = format!("{path}.skills[{index}]");
            if !skills.insert(skill.skill.as_str()) {
                self.issue(
                    "character.skill.duplicate",
                    format!("{skill_path}.skill"),
                    format!("skill {:?} is declared more than once", skill.skill),
                );
            }
            if skill.experience < 0 {
                self.issue(
                    "character.skill.experience.negative",
                    format!("{skill_path}.experience"),
                    "skill experience must not be negative",
                );
            }
            match self.catalogue.skill(&skill.skill) {
                None => self.issue(
                    "character.skill.unknown",
                    format!("{skill_path}.skill"),
                    format!("unknown skill {:?}", skill.skill),
                ),
                Some(reference) => {
                    if reference
                        .profession
                        .is_some_and(|profession| profession != character.profession)
                    {
                        self.issue(
                            "character.skill.profession",
                            format!("{skill_path}.skill"),
                            "learned skill does not belong to the character profession",
                        );
                    }
                    if skill.level > reference.max_level {
                        self.issue(
                            "character.skill.level.limit",
                            format!("{skill_path}.level"),
                            format!(
                                "skill level exceeds catalogue maximum {}",
                                reference.max_level
                            ),
                        );
                    }
                }
            }
        }

        let mut quick_slots = BTreeSet::new();
        for (index, quick) in character.quick_skills.iter().enumerate() {
            let quick_path = format!("{path}.quick_skills[{index}]");
            if quick.slot >= 10 {
                self.issue(
                    "character.quick_skill.slot.range",
                    format!("{quick_path}.slot"),
                    "quick skill slot must be below 10",
                );
            } else if !quick_slots.insert(quick.slot) {
                self.issue(
                    "character.quick_skill.slot.duplicate",
                    format!("{quick_path}.slot"),
                    format!("quick skill slot {} is assigned more than once", quick.slot),
                );
            }
            if !skills.contains(quick.skill.as_str()) {
                self.issue(
                    "character.quick_skill.unlearned",
                    format!("{quick_path}.skill"),
                    format!(
                        "quick skill {:?} is not in the learned skill list",
                        quick.skill
                    ),
                );
            }
        }
    }

    fn validate_guilds(
        &mut self,
        world: &TestWorld,
        characters: &BTreeSet<&str>,
        _professions: &BTreeMap<&str, crate::ProfessionSeed>,
    ) {
        let mut guild_ids = BTreeSet::new();
        let mut guild_names = BTreeSet::new();
        let mut memberships = BTreeSet::new();
        for (guild_index, guild) in world.guilds.iter().enumerate() {
            let path = format!("guilds[{guild_index}]");
            if guild.id.trim().is_empty() {
                self.issue(
                    "guild.id.empty",
                    format!("{path}.id"),
                    "guild handle must not be empty",
                );
            } else if !guild_ids.insert(guild.id.as_str()) {
                self.issue(
                    "guild.id.duplicate",
                    format!("{path}.id"),
                    format!("duplicate guild handle {:?}", guild.id),
                );
            }
            if guild.name.trim().is_empty() {
                self.issue(
                    "guild.name.empty",
                    format!("{path}.name"),
                    "guild name must not be empty",
                );
            } else if !guild_names.insert(guild.name.as_str()) {
                self.issue(
                    "guild.name.duplicate",
                    format!("{path}.name"),
                    format!("duplicate guild name {:?}", guild.name),
                );
            }
            if guild.level == 0 {
                self.issue(
                    "guild.level.zero",
                    format!("{path}.level"),
                    "guild level must be at least 1",
                );
            }
            for (field, value) in [
                ("experience", guild.experience),
                ("fame", i64::from(guild.fame)),
                ("treasury", guild.treasury),
            ] {
                if value < 0 {
                    self.issue(
                        "guild.value.negative",
                        format!("{path}.{field}"),
                        "guild value must not be negative",
                    );
                }
            }
            let capacity = usize::from(guild.level) * 10;
            if guild.members.len() > capacity {
                self.issue(
                    "guild.members.capacity",
                    format!("{path}.members"),
                    format!(
                        "{} members exceed source capacity {capacity}",
                        guild.members.len()
                    ),
                );
            }
            let mut local_members = BTreeSet::new();
            let mut master_count = 0;
            for (member_index, member) in guild.members.iter().enumerate() {
                let member_path = format!("{path}.members[{member_index}]");
                if !characters.contains(member.character.as_str()) {
                    self.issue(
                        "guild.member.character.unknown",
                        format!("{member_path}.character"),
                        format!("unknown character handle {:?}", member.character),
                    );
                }
                if !local_members.insert(member.character.as_str()) {
                    self.issue(
                        "guild.member.duplicate",
                        format!("{member_path}.character"),
                        "character occurs more than once in this roster",
                    );
                }
                if !memberships.insert(member.character.as_str()) {
                    self.issue(
                        "guild.member.multiple_guilds",
                        format!("{member_path}.character"),
                        "character belongs to more than one guild",
                    );
                }
                if member.authority == crate::GuildAuthoritySeed::Master {
                    master_count += 1;
                }
                if member.position.trim().is_empty() {
                    self.issue(
                        "guild.member.position.empty",
                        format!("{member_path}.position"),
                        "source position label must not be empty",
                    );
                }
                if member.title.trim().is_empty() {
                    self.issue(
                        "guild.member.title.empty",
                        format!("{member_path}.title"),
                        "source title must not be empty",
                    );
                }
                if member.contribution < 0 {
                    self.issue(
                        "guild.member.contribution.negative",
                        format!("{member_path}.contribution"),
                        "member contribution must not be negative",
                    );
                }
            }
            if master_count != 1 {
                self.issue(
                    "guild.master.count",
                    format!("{path}.members"),
                    format!("guild must contain exactly one typed master, found {master_count}"),
                );
            }
            let mut notice_ids = BTreeSet::new();
            let notice_capacity = 10 + usize::from(guild.level);
            if guild.notices.len() > notice_capacity {
                self.issue(
                    "guild.notices.capacity",
                    format!("{path}.notices"),
                    format!(
                        "{} notices exceed source capacity {notice_capacity}",
                        guild.notices.len()
                    ),
                );
            }
            for (notice_index, notice) in guild.notices.iter().enumerate() {
                let notice_path = format!("{path}.notices[{notice_index}]");
                if notice.id == 0 {
                    self.issue(
                        "guild.notice.id.zero",
                        format!("{notice_path}.id"),
                        "notice id must be positive",
                    );
                } else if !notice_ids.insert(notice.id) {
                    self.issue(
                        "guild.notice.id.duplicate",
                        format!("{notice_path}.id"),
                        format!("duplicate notice id {:?}", notice.id),
                    );
                }
                if !local_members.contains(notice.author.as_str()) {
                    self.issue(
                        "guild.notice.author.not_member",
                        format!("{notice_path}.author"),
                        "notice author must reference a member of the same guild",
                    );
                }
                if notice.text.trim().is_empty() {
                    self.issue(
                        "guild.notice.text.empty",
                        format!("{notice_path}.text"),
                        "notice text must not be empty",
                    );
                }
            }
        }
    }
}
