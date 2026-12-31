"""Real registration/create/open-pack/relogin matrix; never inject player or inventory state."""
import argparse
from collections import Counter
import json
import re
from pathlib import Path
import subprocess
from urllib.parse import unquote
import uuid

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME


# 新手大礼包 of 3.0 (docs/new-character-starter-pack.md, "XLQY 3.0 变更说明";
# data/v3/economy.json starter_pack): a new character is a level-1 白名 holding
# 尺素仙笺 and the unopened pack. Opening it grants the plain level-50 set of
# the class and gender, the bound level-50 宝器 mount of the class, 仙灵兽 (level
# 60, 5 stars, 220 faith), the first 飞升丹, the two permanent scrolls and 3
# 经验丹.
OUTFITS = {
    'warrior-male': ('释家', '幽冥头盔 苍山点翠 启缘银戒 启缘银戒 金刚护腕 龙麟圣铠 战神之靴 闪电刀', '雷霆'),
    'mage-male': ('儒家', '八星冠 苍山点翠 启缘银戒 启缘银戒 疾电护手 曜日法袍 噬魂靴 佛法之杖', '乱羽'),
    'taoist-male': ('道家', '天命道冠 苍山点翠 启缘银戒 启缘银戒 仙云护腕 真武道袍 追风靴 幽冥剑', '幻象'),
    'warrior-female': ('释家', '金莲冠 五色项链 缘启银戒 缘启银戒 幻影手镯 梦幻之铠 流云映月靴 修罗刀', '雷霆'),
    'mage-female': ('儒家', '金凤钗 五色项链 缘启银戒 缘启银戒 闪烁手镯 万象法袍 青芒鳞靴 轮回法杖', '乱羽'),
    'taoist-female': ('道家', '凤羽钗 五色项链 缘启银戒 缘启银戒 平静手镯 粉彩蝶衣 朝霞映日靴 天雷剑', '幻象'),
}
PACK_ITEM = '新手大礼包'
EXP_PILL = '经验丹'
PET = '仙灵兽'
SUPPLIES = {'尺素仙笺': 1, '一次飞升丹': 1, '土地卷轴': 1, '秘境卷轴': 1, '回城卷轴': 1,
            '随机传送卷轴': 1}

# b76947121 packed frame keys: xlqy://generated/mount/<rider>/<id>/<gender>/
# <stand|run>/... and xlqy://generated/player/<variant>/<action>/..., where a
# non-standing action is "1" + its UTF-8 bytes in hex.
MOUNT_KEYS = {variant: variant.replace('-', '/', 1) for variant in OUTFITS}


def mount_frame(url, variant, action):
    rider, gender = MOUNT_KEYS[variant].split('/')
    return re.search(rf'/mount/{rider}/\d+/{gender}/{action}/', unquote(url)) is not None


def player_action_in(url, action):
    token = '/1' + action.encode('utf-8').hex() + '/'
    return f'a={action}' in unquote(url) or token in url


def observe(browser):
    return browser.ev("(()=>{let r=JSON.parse(window.xlqy_render());return {character:r.character_state,inventory:r.inventory_state,skills:r.test_character,player:r.player,icons:r.ui_trace.nodes.filter(n=>/^inventory\\.(bag|equip)\\.\\d+\\.icon$/.test(n.id)),wasm:performance.getEntriesByType('resource').map(r=>r.name).filter(n=>n.endsWith('.wasm'))};})()")


def inventory_ready(browser, toggle=True):
    if toggle:
        browser.pw('press', 'E')
    browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    browser.wait("(()=>{let r=JSON.parse(window.xlqy_render());return ['bag','equip'].every(g=>r.inventory_state[g].every(i=>{let n=r.ui_trace.nodes.find(n=>n.id==='inventory.'+g+'.'+i.index+'.icon');return n?.visible && n.components.image_asset_state==='Loaded';}));})()")


def assess_movement(observation):
    errors = []
    if observation.get('moving_frames', 0) <= 0:
        errors.append('real-pointer-click-produced-no-moving-frame')
    if observation.get('invisible_frames', 0) != 0:
        errors.append('player-sprite-disappeared-while-walking')
    if not any(player_action_in(url, '跑步') for url in observation.get('urls', [])):
        errors.append('walking-did-not-use-source-run-action')
    if observation.get('actor_failures', 0) != 0:
        errors.append('actor-sprite-failure-during-walk')
    before, after = observation.get('before'), observation.get('after')
    if not before or not after or before == after:
        errors.append('authoritative-position-did-not-change')
    return errors


GROUND_OFFSETS = [(128, 0), (-128, 0), (0, 96), (0, -96), (160, 96), (-160, 96), (160, -96), (-160, -96)]


def ground_offsets(browser):
    """Ground click offsets that are not on an NPC.

    The 白名 start is in 杭州城 beside 开服奖励使者 and 活动大使 (6ed0f114c), so
    a fixed offset can land on an actor and start a talk instead of a walk.
    """
    actors = browser.ev(
        "JSON.parse(window.xlqy_render()).entities.map(e=>[e.screen_x,e.screen_y])"
    )
    return [
        (dx, dy) for dx, dy in GROUND_OFFSETS
        if all(abs(dx - x) > 48 or abs(dy - (y - 24)) > 64 for x, y in actors)
    ]


def move_with_pointer(browser):
    """Exercise the normal canvas click path and preserve every walking frame."""
    if 'Inventory' in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.pw('press', 'E')
        browser.wait("!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    browser.wait("!JSON.parse(window.xlqy_render()).player.moving")
    browser.ev(
        "(()=>{const r=JSON.parse(xlqy_render());const o=window.__starterMotion={"
        "before:r.player.confirmed,moving_frames:0,invisible_frames:0,urls:[],"
        "actor_failures:0,started:false,ended:false};const sample=()=>{"
        "const r=JSON.parse(xlqy_render());if(o.ended)return;"
        "o.actor_failures=Math.max(o.actor_failures,r.actor_sprites.failed);"
        "if(r.player.moving){o.started=true;o.moving_frames++;"
        "if(!r.player.sprite_drawn)o.invisible_frames++;"
        "if(!o.urls.includes(r.player.frame_url))o.urls.push(r.player.frame_url);"
        "}else if(o.started){o.ended=true;o.after=r.player.confirmed;return;}"
        "requestAnimationFrame(sample);};requestAnimationFrame(sample);return true;})()"
    )
    # The original spawn point can have a blocked cell on one side. These are
    # separate ordinary canvas clicks, not direct walk/debug commands.
    for dx, dy in ground_offsets(browser):
        x, y = browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
            "const s=Math.min(c.width/800,c.height/600);"
            f"return [Math.round(c.left+c.width/2+({dx})*s),"
            f"Math.round(c.top+c.height/2+({dy})*s)];}})()"
        )
        browser.pw('hover-at', str(x), str(y))
        browser.ev('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
        browser.pw('click-at', str(x), str(y))
        browser.ev('new Promise(r=>setTimeout(()=>r(true),700))')
        if browser.ev('window.__starterMotion.started'):
            break
    browser.wait('window.__starterMotion.ended===true')
    observation = browser.ev('window.__starterMotion')
    errors = assess_movement(observation)
    assert not errors, {'errors': errors, 'observation': observation}
    return observation


def mount_with_key_and_pointer(browser, variant):
    """Prove the starter mount's source stand and run composites both render."""
    if browser.ev("JSON.parse(window.xlqy_render()).character_state.mounted"):
        browser.pw('press', 'Q')
        browser.wait("!JSON.parse(window.xlqy_render()).character_state.mounted")
    browser.ev('new Promise(r=>setTimeout(()=>r(true),1100))')
    browser.pw('press', 'Q')
    browser.wait(
        "(()=>{const r=JSON.parse(window.xlqy_render());return "
        "r.character_state.mounted&&r.player.action==='骑站'"
        "&&r.player.mount_sprite_drawn&&r.player.frame_url.includes('/mount/');})()"
    )
    standing = browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render());return "
        "{character:r.character_state,player:r.player,actors:r.actor_sprites};})()"
    )
    assert mount_frame(standing['player']['frame_url'], variant, 'stand'), standing
    browser.ev(
        "(()=>{const r=JSON.parse(xlqy_render());const o=window.__starterMountMotion={"
        "before:r.player.confirmed,moving_frames:0,missing_frames:0,urls:[],"
        "actions:[],actor_failures:0,started:false,ended:false};const sample=()=>{"
        "const r=JSON.parse(xlqy_render());if(o.ended)return;"
        "o.actor_failures=Math.max(o.actor_failures,r.actor_sprites.failed);"
        "if(r.player.moving){o.started=true;o.moving_frames++;"
        "if(!r.player.mount_sprite_drawn)o.missing_frames++;"
        "if(!o.urls.includes(r.player.frame_url))o.urls.push(r.player.frame_url);"
        "if(!o.actions.includes(r.player.action))o.actions.push(r.player.action);"
        "}else if(o.started){o.ended=true;o.after=r.player.confirmed;return;}"
        "requestAnimationFrame(sample);};requestAnimationFrame(sample);return true;})()"
    )
    for dx, dy in ground_offsets(browser):
        x, y = browser.ev(
            "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
            "const s=Math.min(c.width/800,c.height/600);"
            f"return [Math.round(c.left+c.width/2+({dx})*s),"
            f"Math.round(c.top+c.height/2+({dy})*s)];}})()"
        )
        browser.pw('hover-at', str(x), str(y))
        browser.ev('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
        browser.pw('click-at', str(x), str(y))
        browser.ev('new Promise(r=>setTimeout(()=>r(true),700))')
        if browser.ev('window.__starterMountMotion.started'):
            break
    browser.wait('window.__starterMountMotion.ended===true')
    movement = browser.ev('window.__starterMountMotion')
    assert movement['moving_frames'] > 0, movement
    assert movement['missing_frames'] == 0, movement
    assert movement['actor_failures'] == 0, movement
    assert movement['before'] != movement['after'], movement
    assert '骑行' in movement['actions'], movement
    assert any(mount_frame(url, variant, 'run') for url in movement['urls']), movement
    browser.ev('new Promise(r=>setTimeout(()=>r(true),1100))')
    browser.pw('press', 'Q')
    browser.wait(
        "(()=>{const r=JSON.parse(window.xlqy_render());return "
        "!r.character_state.mounted&&!r.player.mount_sprite_drawn"
        "&&r.player.action==='站立';})()"
    )
    return {'standing': standing, 'movement': movement}


def bag_counts(inventory):
    counts = Counter()
    for item in inventory['bag']:
        counts[item['name']] += item['quantity']
    return counts


def assert_common(state, variant):
    character, inventory = state['character'], state['inventory']
    profession = OUTFITS[variant][0]
    # 3.0 has one currency: 10万钱 and no 元宝 (economy.json starter_pack.money,
    # starter_pack/contents.rs START_GOLD / START_ITEM_GOLD).
    assert (character['gold'], character['item_gold']) == (100_000, 0), character
    skills = state['skills']['skill_levels']
    # 采矿, 摘取 and 剥取 start at rank 5, every other skill at 1 (2026-12-13).
    ranks = {skill: 5 for skill in ('生活/挖矿', '生活/采集', '生活/剥取')}
    assert len(skills) == 64 and all(rank == ranks.get(s, 1) for s, rank in skills), skills
    assert sum(s.startswith('生活/') for s, _ in skills) == 13, skills
    assert sum(s.startswith(profession + '/') for s, _ in skills) == 51, skills
    assert state['player']['sprite_drawn'], state['player']
    assert all(i['definition_id'] and i['icon'] for group in ('bag', 'equip') for i in inventory[group])
    for group in ('bag', 'equip'):
        for item in inventory[group]:
            icon = next(n for n in state['icons'] if n['id'] == f"inventory.{group}.{item['index']}.icon")
            assert icon['visible'] and icon['components']['image_asset_state'] == 'Loaded', icon
            assert icon['paint'][0]['asset_id'] == item['icon'], (item, icon)
            # An original icon is a pack asset; the icons drawn for 3.0
            # (items/v3/*.png) are files under the static asset root.
            place = '/static/assets/' if item['icon'].startswith('items/v3/') else '/asset/'
            assert icon['components']['image_path'].endswith(place + item['icon']), icon


def assert_new_character(state, variant):
    """6ed0f114c: a new character is a level-1 白名 with only the pack."""
    character, inventory = state['character'], state['inventory']
    assert (character['asc_class'], character['level']) == (0, 1), character
    assert bag_counts(inventory) == Counter({'尺素仙笺': 1, PACK_ITEM: 1}), inventory
    assert inventory['equip'] == [], inventory
    assert_common(state, variant)


def assert_opened_pack(state, variant):
    """The opened pack holds the outfit, mount, pet, supplies and 3 经验丹."""
    _, outfit, mount = OUTFITS[variant]
    expected = Counter(outfit.split()) + Counter({mount: 1, PET: 1, EXP_PILL: 3}) + Counter(SUPPLIES)
    assert bag_counts(state['inventory']) == expected, state['inventory']
    assert state['inventory']['equip'] == [], state['inventory']
    assert_common(state, variant)


def assert_starter(state, variant):
    """After one 经验丹 (白名 cap 60) the mount and pet are worn.

    The tier-50 outfit stays in the bag: its pieces also need attribute
    points (equipment::validate_equippable answers strength-requirement for
    an unallocated level-60 白名), which this journey does not spend.
    """
    character, inventory = state['character'], state['inventory']
    _, outfit, mount = OUTFITS[variant]
    assert (character['asc_class'], character['level']) == (0, 60), character
    assert Counter(i['name'] for i in inventory['equip']) == Counter([mount, PET]), inventory
    assert sorted(i['index'] for i in inventory['equip']) == [8, 9], inventory
    pet = next(i for i in inventory['equip'] if i['index'] == 9)
    # economy.json starter_pack.pet: level 60, 5 stars, 220 faith.
    assert (pet['name'], pet['pet_level'], pet['enchant'], pet['pet_faith']) == (PET, 60, 5, 220), pet
    assert pet['pet_life'] > 0
    saddle = next(i for i in inventory['equip'] if i['index'] == 8)
    # The class's level-50 mount as a 极品宝器 (item class 2, quality 4;
    # starter_pack/mount.rs, owner 2026-12-26).
    assert (saddle['name'], saddle['item_class'], saddle['quality']) == (mount, 2, 4), saddle
    expected_bag = Counter(SUPPLIES) + Counter({EXP_PILL: 2}) + Counter(outfit.split())
    assert bag_counts(inventory) == expected_bag, inventory
    assert_common(state, variant)


def bag_index(browser, name):
    return browser.ev(
        "(()=>{const i=JSON.parse(window.xlqy_render()).inventory_state.bag.find(i=>i.name==="
        + json.dumps(name) + ");return i?i.index:null;})()"
    )


ITEM_MENU = "(JSON.parse(window.xlqy_render()).semantic_ids??[]).includes('inventory.item-menu.action.0')"


def use_bag_item(browser, name, until, row=0):
    """Right-click a bag item and pick a row of the source item menu
    (使用, 装备, 命名, 认主, 拆分, 出售, 销毁), as the character inventory E2E
    does for the pack since 967a3bf3f."""
    index = bag_index(browser, name)
    assert index is not None, f'{name} is not in the bag'
    if browser.ev(ITEM_MENU):
        browser.pw('press', 'Escape')
    browser.click(f'inventory.bag.{index}', secondary=True)
    browser.wait(ITEM_MENU)
    browser.settle_paint()
    browser.click(f'inventory.item-menu.action.{row}')
    browser.wait(until)
    browser.settle_paint()


def open_pack_and_wear(browser, variant):
    _, outfit, mount = OUTFITS[variant]
    rendered = "JSON.parse(window.xlqy_render())"
    use_bag_item(
        browser, PACK_ITEM,
        f"{rendered}.inventory_state.bag.some(i=>i.name==='{EXP_PILL}'&&i.quantity===3)",
    )
    inventory_ready(browser, toggle=False)
    opened = observe(browser)
    assert_opened_pack(opened, variant)
    use_bag_item(browser, EXP_PILL, f"{rendered}.character_state.level===60")
    for name in [mount, PET]:
        worn = browser.ev(f"{rendered}.inventory_state.equip.length")
        use_bag_item(
            browser, name, f"{rendered}.inventory_state.equip.length==={worn + 1}", row=1
        )
    inventory_ready(browser, toggle=False)
    return opened


def create(browser, variant, account):
    # Arrange: register a unique empty account through actual login controls.
    browser.reach_login_screen()
    browser.click('session.login.clear')
    for field, value in [('account', account), ('password', 'playpass')]:
        browser.click('session.login.' + field)
        for char in value:
            browser.pw('press', char)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click('session.character-select.create')
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click('session.character-create.choice.' + variant)
    browser.click('session.character-create.name')
    for char in 'St' + account[2:]:
        browser.pw('press', char)
    # Act: the real server create operation executes original script + defaults.
    browser.click('session.character-create.confirm')
    # Assert: fail on missing world/player before inspecting unrelated defaults.
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    inventory_ready(browser)
    fresh = observe(browser)
    assert_new_character(fresh, variant)
    opened = open_pack_and_wear(browser, variant)
    state = observe(browser)
    assert_starter(state, variant)
    return {'fresh': fresh, 'opened': opened, 'worn': state}, move_with_pointer(browser)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--url', required=True)
    parser.add_argument('--work-dir', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--variant', choices=OUTFITS)
    args = parser.parse_args()
    assert not args.out.exists(), 'preserve previous evidence'
    assert not args.work_dir.exists(), 'task-specific Pwright directory already exists'
    args.work_dir.mkdir(parents=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, 'start'], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, 'status'], check=True, capture_output=True, text=True)
    browser = GameBrowser(args.work_dir)
    report = {'status': 'running', 'cases': []}
    try:
        browser.pw('open', args.url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report['websocket'] = browser.websocket_preflight()
        for variant in ([args.variant] if args.variant else OUTFITS):
            account = 'st' + uuid.uuid4().hex[:8]
            case = {'variant': variant, 'account': account}
            report['cases'].append(case)
            case['created'], case['created_movement'] = create(browser, variant, account)
            case['created_mount'] = mount_with_key_and_pointer(browser, variant)
            # Arrange: freshly created account above. Act: disconnect and login.
            browser.login(account)
            inventory_ready(browser)
            # Assert: no duplicate grant or loss after persisted reload.
            case['reloaded'] = observe(browser)
            assert_starter(case['reloaded'], variant)
            assert case['created']['worn']['inventory'] == case['reloaded']['inventory']
            case['reloaded_movement'] = move_with_pointer(browser)
            case['reloaded_mount'] = mount_with_key_and_pointer(browser, variant)
            browser.pw(
                'screenshot', '--filename',
                str(args.out.parent / f"starter-{variant}.png")
            )
            case['status'] = 'passed'
            print(variant + ': passed', flush=True)
        report['status'] = 'passed'
    except Exception as error:
        report.update(status='failed', error=str(error))
        try:
            report['failure'] = observe(browser)
            report['failure_record'] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {last:r.last_action,"
                "ui:JSON.parse(window.xlqy_ui_state()),semantic:r.semantic_ids.filter(i=>i.startsWith('inventory.item-menu')||i.startsWith('modal')),"
                "chat:(r.chat?.lines??r.chat?.messages??[]).slice(-6)};})()"
            )
        except Exception as diagnostic_error:
            report['diagnostic_error'] = str(diagnostic_error)
        raise
    finally:
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        try:
            browser.pw('close')
        except subprocess.CalledProcessError:
            pass
        print(json.dumps({'status': report['status'], 'cases': len(report['cases'])}))


if __name__ == '__main__':
    main()
