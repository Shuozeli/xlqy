"""Curated selection of baked UI text (Phase 3, docs/design/i18n-english.md §11).

Started from the OCR pass (data/i18n/work/images/ocr.json); the Chinese was
corrected by hand where the recognizer misread a glyph, and boxes are OCR
hints that build_ui_image_i18n.py snaps to the glyph pixels. Every image the
OCR flagged is either listed in IMAGES or in LEFT with a reason.

render:
- "baked": the English variant has the text drawn in with the song12 glyphs
  (same font, same black outline as the client's text painter).
- "runtime": the variant is clean; the client draws the English labels with
  its song12 painter from the compiled table (help sheets).

Label tuple: (zh, [x, y, w, h], kind[, options]). Kinds: title, label,
paragraph (word-wrapped block), map_label, notice. Options: align
("left"/"center"/"right"), grow (px), slot ([x, y, w, h], the area English may use),
en (a reviewed translation that replaces the catalog/LLM one).
"""

PANEL_TITLE = "title"

IMAGES = {
    # ---------------------------------------------------- window title bands
    "items/panel-inventory_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("道具装备", [119, 9, 56, 14], "title"),
        ("物攻", [213, 46, 28, 13], "label"),
        ("物防", [213, 63, 27, 13], "label"),
        ("法攻", [213, 81, 28, 13], "label"),
        ("法防", [213, 99, 27, 13], "label"),
        ("命中", [213, 116, 27, 12], "label"),
        ("闪避", [212, 133, 28, 13], "label"),
        ("武器", [70, 55, 29, 13], "label", {"align": "center"}),
        ("头盔", [109, 53, 28, 14], "label", {"align": "center"}),
        ("宠物", [30, 76, 28, 14], "label", {"align": "center"}),
        ("戒指", [149, 79, 29, 13], "label", {"align": "center"}),
        ("衣服", [71, 97, 28, 13], "label", {"align": "center"}),
        ("项链", [111, 97, 27, 13], "label", {"align": "center"}),
        ("坐骑", [28, 122, 30, 14], "label", {"align": "center"}),
        ("戒指", [149, 121, 30, 13], "label", {"align": "center"}),
        ("靴子", [71, 140, 28, 12], "label", {"align": "center"}),
        ("护腕", [109, 139, 31, 13], "label", {"align": "center"}),
    ]},
    "items/panel-crafting_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("生活技能", [121, 9, 50, 14], "title")]},
    "items/panel-exit_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("系统菜单", [58, 9, 49, 14], "title")]},
    "items/panel-game-help_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("帮助", [216, 10, 30, 12], "title")]},
    "items/panel-shop_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("物品买卖", [118, 8, 52, 16], "title")]},
    "items/panel-store_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("我的仓库", [120, 10, 50, 12], "title")]},
    "items/panel-system_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("游戏选项", [122, 8, 50, 14], "title")]},
    "items/panel-top-ten_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("风云榜", [212, 9, 48, 14], "title")]},
    "items/panel-vending_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("我的商店", [120, 10, 50, 12], "title")]},
    "trade/panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("物品交易", [120, 10, 51, 14], "title")]},
    "tasks/task_log_panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("任务记录", [122, 8, 50, 15], "title")]},
    "tasks/task_query_panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("任务NPC查询", [116, 8, 68, 14], "title")]},
    "message-box/panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("系统信息提示", [120, 10, 74, 15], "title")]},
    "game-hud/chat-message-box-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("系统信息提示", [120, 10, 74, 15], "title")]},
    "character-creation/images/creation-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("角色选择", [112, 9, 50, 14], "title", {"en": "Character"})]},
    "session/images/character-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("角色选择", [48, 9, 50, 14], "title", {"en": "Character"})]},
    "session/images/login-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("请输入游戏帐号和密码", [97, 17, 121, 14], "title"),
        ("帐号", [68, 60, 26, 14], "label"),
        ("密码", [68, 97, 26, 13], "label"),
        ("记住帐号", [198, 114, 50, 14], "label", {"align": "left"}),
    ]},
    "character-team/images/character-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("角色属性", [110, 10, 70, 12], "title"),
        ("姓名", [134, 36, 24, 14], "label"),
        ("职业", [134, 54, 25, 13], "label"),
        ("等级", [134, 73, 25, 13], "label"),
        ("经验", [134, 90, 25, 13], "label"),
        ("元神", [133, 108, 26, 14], "label"),
        ("声望", [134, 126, 24, 15], "label"),
        ("排名", [133, 144, 25, 14], "label"),
        ("花名", [134, 162, 25, 13], "label"),
        ("力量", [26, 167, 26, 12], "label"),
        ("敏捷", [26, 184, 25, 14], "label"),
        ("好感", [133, 198, 26, 15], "label"),
        ("体质", [26, 202, 26, 13], "label"),
        ("精神", [26, 220, 25, 14], "label"),
        ("攻防五行", [134, 238, 49, 14], "label", {"en": "Elements"}),
        ("潜能", [27, 256, 25, 13], "label", {"en": "Pts"}),
        ("物理攻防", [133, 256, 50, 15], "label"),
        ("命中", [26, 274, 24, 12], "label"),
        ("法术攻防", [133, 274, 49, 15], "label"),
        ("闪避", [26, 292, 25, 13], "label"),
        ("火系攻防", [134, 292, 48, 13], "label"),
        ("生命", [26, 310, 24, 14], "label"),
        ("电系攻防", [134, 310, 48, 14], "label"),
        ("体力", [26, 327, 25, 14], "label"),
        ("冰系攻防", [134, 328, 49, 13], "label"),
        ("法力", [26, 346, 25, 13], "label"),
        ("毒系攻防", [133, 346, 48, 14], "label"),
    ]},
    "character-team/images/nearby-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("玩家交互", [117, 10, 50, 14], "title", {"en": "Interact"}),
        ("附近玩家", [63, 46, 50, 14], "label", {"align": "center"}),
    ]},
    "character-team/images/team-panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("组队界面", [117, 9, 51, 15], "title", {"en": "Party"}),
        ("玩家名单", [63, 44, 50, 15], "label", {"align": "center"}),
        ("队员名单", [196, 44, 50, 15], "label", {"align": "center"}),
        ("物品拾取方式", [54, 267, 72, 13], "label", {"align": "center"}),
        ("经验分配方式", [182, 288, 76, 15], "label", {"align": "center"}),
        ("个人拾取", [72, 287, 50, 14], "label", {"align": "left"}),
        ("自由拾取", [74, 307, 49, 14], "label", {"align": "left"}),
        ("轮流拾取", [75, 327, 49, 14], "label", {"align": "left"}),
        ("独享分配", [205, 308, 50, 14], "label", {"align": "left"}),
        ("平均分配", [204, 328, 51, 13], "label", {"align": "left"}),
    ]},
    "guild/panel_f000.png": {"render": "baked", "group": "panel", "labels": [
        ("帮派信息", [199, 10, 66, 14], "title"),
        ("帮派公告", [132, 38, 52, 15], "label", {"align": "center"}),
        ("帮派名称", [311, 38, 49, 13], "label"),
        ("帮主名称", [310, 57, 50, 15], "label"),
        ("帮派等级", [311, 74, 49, 13], "label"),
        ("帮派经验", [310, 92, 50, 14], "label"),
        ("帮派声望", [310, 110, 50, 14], "label"),
        ("帮派资金", [310, 128, 50, 15], "label", {"en": "Treasury"}),
        ("帮派人数", [311, 146, 49, 14], "label"),
        ("帮内成员", [59, 165, 50, 14], "label", {"align": "center"}),
        ("帮内职位", [199, 165, 49, 13], "label", {"align": "center"}),
        ("帮内称号", [354, 165, 48, 13], "label", {"align": "center"}),
    ]},
    # ------------------------------------------- character creation labels
    "character-creation/images/archetype-mage-male_f000.png": {"render": "baked", "group": "label", "labels": [
        ("儒家 男", [76, 44, 44, 14], "label", {"align": "center", "en": "Sch. M"})]},
    "character-creation/images/archetype-mage-female_f000.png": {"render": "baked", "group": "label", "labels": [
        ("儒家 女", [76, 44, 44, 14], "label", {"align": "center", "en": "Sch. F"})]},
    "character-creation/images/archetype-taoist-male_f000.png": {"render": "baked", "group": "label", "labels": [
        ("道家 男", [76, 44, 44, 14], "label", {"align": "center", "en": "Tao. M"})]},
    "character-creation/images/archetype-taoist-female_f000.png": {"render": "baked", "group": "label", "labels": [
        ("道家 女", [76, 44, 44, 14], "label", {"align": "center", "en": "Tao. F"})]},
    "character-creation/images/archetype-warrior-male_f000.png": {"render": "baked", "group": "label", "labels": [
        ("释家 男", [76, 44, 44, 14], "label", {"align": "center", "en": "Bud. M"})]},
    "character-creation/images/archetype-warrior-female_f000.png": {"render": "baked", "group": "label", "labels": [
        ("释家 女", [76, 44, 44, 14], "label", {"align": "center", "en": "Bud. F"})]},
    # ------------------------------------------------------------ help sheets
    "items/help-wuxing_f000.png": {"render": "runtime", "group": "help", "labels": [
        ("五行生克关系：", [66, 112, 84, 17], "label", {"align": "left"}),
        ("五行相生的次序是：木生火，火生土，土生金，金生水，水生木。（如图，绿线所构成的关系，为相生。）",
         [66, 131, 348, 38], "paragraph"),
        ("五行的相克次序为：木克土，土克水，水克火，火克金，金克木。（如图，红线所构成的关系，为相克。）",
         [66, 173, 348, 38], "paragraph"),
        ("仙侣奇缘装备分为攻击五行和防御五行两种，决定这两种五行属性的是武器和衣服，与其它装备无关。"
         "五行攻防力的大小，是由其它装备对武器或衣服的五行属性进行加成或减弱来决定的。（如图所示）。"
         "例：武器的五行是木，如果希望五行攻击增强，其它装备可配水属性，因为水生木。于是攻击五行会增加；"
         "相反的，如果装备配的是金属性，因为金克木，这时武器的五行攻击就会被减弱。衣服所决定的防御五行同上。",
         [66, 300, 372, 142], "paragraph"),
        ("金", [534, 87, 13, 14], "label", {"align": "center", "en": "Metal", "slot": [524, 87, 32, 14]}),
        ("土", [460, 133, 14, 14], "label", {"align": "center", "en": "Earth", "slot": [451, 133, 32, 14]}),
        ("水", [600, 133, 13, 13], "label", {"align": "center", "en": "Water", "slot": [590, 133, 32, 13]}),
        ("火", [486, 213, 14, 14], "label", {"align": "center", "en": "Fire", "slot": [477, 213, 32, 14]}),
        ("木", [576, 214, 15, 14], "label", {"align": "center", "en": "Wood", "slot": [567, 214, 32, 14]}),
        ("相克", [708, 191, 25, 13], "label", {"align": "left"}),
        ("相生", [707, 212, 26, 14], "label", {"align": "left"}),
        ("头戴", [522, 308, 30, 16], "label", {"align": "center"}),
        ("护腕", [584, 334, 30, 15], "label", {"align": "center"}),
        ("佩戴", [462, 340, 30, 15], "label", {"align": "center"}),
        ("装备", [526, 378, 28, 14], "label", {"align": "center"}),
        ("戒指", [444, 390, 28, 16], "label", {"align": "center"}),
        ("戒指", [608, 392, 30, 15], "label", {"align": "center"}),
        ("武器", [524, 406, 27, 15], "label", {"align": "center"}),
        ("脚踩", [460, 446, 30, 16], "label", {"align": "center"}),
        ("宠物", [584, 450, 28, 15], "label", {"align": "center"}),
        ("坐骑", [524, 472, 28, 15], "label", {"align": "center"}),
    ]},
    "items/help-keyboard_f000.png": {"render": "runtime", "group": "help", "labels": [
        ("任务记录", [300, 73, 48, 14], "label", {"align": "center"}),
        ("系统设置", [410, 72, 48, 14], "label", {"align": "center"}),
        ("使用快捷技能", [162, 106, 74, 15], "label", {"align": "center"}),
        ("交易界面", [268, 106, 52, 15], "label", {"align": "center"}),
        ("帮派界面", [436, 110, 50, 15], "label", {"align": "center"}),
        ("物品装备", [242, 139, 49, 14], "label", {"align": "center"}),
        ("截图", [616, 140, 26, 15], "label", {"align": "center"}),
        ("玩家交互", [215, 167, 50, 14], "label", {"align": "center"}),
        ("关闭所有窗口", [40, 174, 72, 14], "label", {"align": "right"}),
        ("使用快捷物品", [42, 224, 72, 14], "label", {"align": "right"}),
        ("改变小地图大小", [28, 244, 87, 14], "label", {"align": "right"}),
        ("开、关小地图", [40, 270, 73, 14], "label", {"align": "right"}),
        ("上、下坐骑", [52, 291, 62, 15], "label", {"align": "right"}),
        ("人物状态", [62, 316, 52, 15], "label", {"align": "right"}),
        ("打坐", [86, 342, 26, 13], "label", {"align": "right"}),
        ("法术技能", [138, 389, 50, 15], "label", {"align": "center"}),
        ("切换到聊天栏", [543, 389, 75, 15], "label", {"align": "center"}),
        ("自动奔跑", [138, 420, 48, 15], "label", {"align": "center"}),
        ("生活技能", [422, 438, 50, 15], "label", {"align": "center"}),
        ("组队界面", [136, 451, 52, 15], "label", {"align": "center"}),
        ("游戏帮助", [334, 460, 52, 15], "label", {"align": "center"}),
        ("好友界面", [260, 484, 52, 15], "label", {"align": "center"}),
        ("世界地图", [382, 486, 48, 14], "label", {"align": "center"}),
        ("自动拾取附近物品", [300, 516, 96, 14], "label", {"align": "center"}),
    ]},
    "items/help-interface_f000.png": {"render": "runtime", "group": "help", "labels": [
        ("所在服务器", [8, 116, 64, 15], "label", {"align": "left"}),
        ("系统时间", [10, 130, 50, 15], "label", {"align": "left"}),
        ("网络速度", [12, 143, 50, 15], "label", {"align": "left"}),
        ("等级", [92, 150, 26, 14], "label", {"align": "center"}),
        ("状态", [130, 126, 28, 15], "label", {"align": "center"}),
        ("生命值", [216, 130, 38, 15], "label", {"align": "center"}),
        ("体力值", [330, 130, 40, 15], "label", {"align": "center"}),
        ("法力值", [442, 128, 41, 16], "label", {"align": "center"}),
        ("怒气值", [550, 130, 40, 15], "label", {"align": "center"}),
        ("放大缩小", [718, 144, 52, 16], "label", {"align": "center"}),
        ("地图坐标", [646, 177, 52, 15], "label", {"align": "center"}),
        ("世界地图", [728, 184, 50, 14], "label", {"align": "center"}),
        ("查询NPC坐标", [721, 229, 74, 15], "label", {"align": "center", "en": "Find NPC"}),
        ("频道", [0, 442, 26, 14], "label", {"align": "left"}),
        ("物品快捷栏", [58, 440, 66, 16], "label", {"align": "center"}),
        ("聊天对象", [169, 455, 50, 15], "label", {"align": "center"}),
        ("技能快捷栏", [330, 454, 64, 16], "label", {"align": "center"}),
        ("删除对话记录", [508, 443, 76, 14], "label", {"align": "center"}),
        ("颜色", [516, 477, 26, 13], "label", {"align": "center", "en": "Col"}),
        ("表情", [548, 477, 26, 14], "label", {"align": "center"}),
        ("回车", [500, 500, 26, 15], "label", {"align": "center"}),
        ("隐藏状态栏", [738, 500, 60, 15], "label", {"align": "center"}),
        ("经验", [760, 584, 28, 14], "label", {"align": "center"}),
    ]},
    # -------------------------------------------------------------- world map
    "items/panel-world-map_f000.png": {"render": "baked", "group": "map", "slot_policy": "free",
        # The map art under the names is busy: one light fill with the client's
        # black outline reads everywhere (the sampled glyph colours vary).
        "colors": {"map_label": "#ffffff", "map_region": "#f0d890"}, "labels": [
        ("北", [680, 36, 26, 26], "map_label", {"align": "center"}),
        ("东", [727, 78, 25, 33], "map_label", {"align": "center"}),
        ("西", [632, 79, 28, 26], "map_label", {"align": "center"}),
        ("南", [681, 123, 24, 31], "map_label", {"align": "center"}),
        ("新疆", [58, 106, 50, 26], "map_region", {"align": "center"}),
        ("西北", [249, 202, 53, 23], "map_region", {"align": "center"}),
        ("西藏", [116, 286, 52, 26], "map_region", {"align": "center"}),
        ("华西", [288, 348, 50, 24], "map_region", {"align": "center", "en": "W. China"}),
        ("华中", [448, 370, 48, 26], "map_region", {"align": "center", "en": "C. China"}),
        ("华东", [568, 377, 44, 23], "map_region", {"align": "center", "en": "E. China"}),
        ("西南", [236, 450, 48, 26], "map_region", {"align": "center"}),
        ("华南", [415, 469, 47, 27], "map_region", {"align": "center", "en": "S. China"}),
        ("万邪岭", [516, 127, 42, 16], "map_label", {"align": "center"}),
        ("泰山", [555, 219, 26, 14], "map_label", {"align": "center"}),
        ("武当山", [421, 272, 39, 15], "map_label", {"align": "center"}),
        ("桐柏山", [499, 288, 38, 14], "map_label", {"align": "center"}),
        ("太湖", [608, 288, 30, 18], "map_label", {"align": "center"}),
        ("天目山", [575, 308, 37, 15], "map_label", {"align": "center"}),
        ("巫山", [442, 308, 26, 12], "map_label", {"align": "center"}),
        ("江陵府", [480, 322, 46, 20], "map_label", {"align": "center"}),
        ("杭州城", [599, 334, 45, 17], "map_label", {"align": "center"}),
        ("仙霞岭", [558, 344, 38, 15], "map_label", {"align": "center"}),
        ("武陵源", [426, 350, 40, 16], "map_label", {"align": "center"}),
        ("天台山", [633, 352, 41, 17], "map_label", {"align": "center"}),
        ("洞庭湖", [502, 373, 42, 14], "map_label", {"align": "center", "en": "Dongting", "slot": [499, 371, 48, 18]}),
        ("雁荡山", [613, 380, 42, 15], "map_label", {"align": "center"}),
        ("衡山", [486, 396, 28, 16], "map_label", {"align": "center"}),
        ("武夷山", [571, 413, 38, 14], "map_label", {"align": "center"}),
        ("苗疆竹林", [383, 420, 51, 15], "map_label", {"align": "center"}),
        ("滇池", [355, 470, 29, 15], "map_label", {"align": "center"}),
    ]},
}

# Flagged by the OCR pass but not translated, with the reason.
LEFT = {
    "game-hud/button-guild_f000.png": "icon glyph 帮 on the guild HUD button (an emblem, 11 px wide; the tooltip is translated)",
    "game-hud/button-guild_f001.png": "icon glyph 帮 on the guild HUD button (pressed frame)",
    "items/help-interface_f000.png#hud-rows": "the two rows of 2-character HUD button captions under the button bar (状态 装备 任务 帮派 PK 坐骑 动作 宠物 设置 / 技能 生活 组队 好友 交易 交互 帮助 召唤 退出): 25 px per caption, the glyph boxes could not be separated reliably",
    "character-team/images/add-button_f000.png": "false positive: the + sign",
    "character-team/images/add-button_f001.png": "false positive: the + sign",
    "game-hud/chat-scroll-down_f000.png": "false positive: the arrow",
    "items/panel-gold_f000.png": "false positive: frame ornament",
    "tasks/question_marker_*": "false positive: the ? marker animation",
    "tasks/vip_question_marker_*": "false positive: the ? marker animation",
    "character-team/images/check-button_f001.png": "false positive: the tick",
    "character-team/images/user-data-panel_f000.png": "false positive: frame ornament",
    "icons (assets/items, assets/skills *_icon)": "14 of 1,311 icons gave a one-character low-confidence reading (<= 0.5) on pixel art; no legible text",
}
