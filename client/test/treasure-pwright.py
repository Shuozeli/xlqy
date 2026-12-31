"""Real chest input: missing key, owned keys, readiness/cancel, open, replay.

Uses an existing isolated preview character in 试炼幻境. Only Arrange walking
uses the normal walk command/pathfinder; chest/shop actions use real CDP input.
It never grants inventory, patches character state, or calls the reward script.
"""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def observe(b):
    return b.ev("(()=>{let r=JSON.parse(window.xlqy_render());return {session:JSON.parse(window.xlqy_session_state()),ui:JSON.parse(window.xlqy_ui_state()),player:r.player,character:r.character_state,inventory:r.inventory_state,cast:r.cast_preparation,last:r.last_action,sequence:r.last_action_seq,chat:r.chat,labels:r.ui_trace.nodes.filter(n=>n.id.startsWith('hud.system-log.')||n.id.startsWith('hud.cast')).map(n=>({id:n.id,paint:n.paint})),wasm:performance.getEntriesByType('resource').map(x=>x.name).filter(x=>x.endsWith('.wasm'))};})()")


def quantity(state, name):
    return sum(i['quantity'] for i in state['inventory']['bag'] if i['name'] == name)


def stable_inventory(state):
    """Compare item ownership without conflating unrelated live pet combat."""
    inventory = json.loads(json.dumps(state['inventory']))
    for section in ('bag', 'equip', 'craft', 'sale'):
        for item in inventory[section]:
            item.pop('pet_life', None)
    return inventory


def stable_character(state):
    """Ignore experience currencies that can advance through live pet combat."""
    character = dict(state['character'])
    character.pop('exp', None)
    character.pop('numen', None)
    return character


def enter_trial_with_starter_scroll(b):
    if b.ev("JSON.parse(window.xlqy_render()).map_name") == "试炼幻境":
        return {"used": False, "reason": "already-in-trial"}
    if not b.ev("JSON.parse(window.xlqy_render()).character_state.mounted"):
        b.pw("press", "Q")
        b.wait("JSON.parse(window.xlqy_render()).character_state.mounted")
    b.click("hud.action.inventory")
    b.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    item = b.ev(
        "JSON.parse(window.xlqy_render()).inventory_state.bag"
        ".find(i=>i.name==='试炼卷轴')"
    )
    assert item is not None and item["quantity"] == 1, "starter trial scroll is missing"
    icon = f"inventory.bag.{item['index']}.icon"
    b.wait(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
        + json.dumps(icon)
        + ");return n?.components?.image_asset_state==='Loaded';})()"
    )
    mounted_rejection = None
    dismounted = False
    if b.ev("JSON.parse(window.xlqy_render()).character_state.mounted"):
        b.click(f"inventory.bag.{item['index']}", secondary=True)
        b.wait("JSON.parse(window.xlqy_render()).semantic_ids.includes('inventory.item-menu.action.0')")
        b.click("inventory.item-menu.action.0")
        b.wait("JSON.parse(window.xlqy_render()).last_action?.reason==='mounted'")
        mounted_rejection = observe(b)
        assert quantity(mounted_rejection, '试炼卷轴') == 1
        assert any(
            line['text'] == '坐骑状态不能执行此操作'
            for line in mounted_rejection['chat']
        ), mounted_rejection['chat']
        assert all(line['text'] != 'mounted' for line in mounted_rejection['chat'])
        if b.ev("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"):
            b.click("window.Inventory.close")
        b.pw("press", "Q")
        b.wait("!JSON.parse(window.xlqy_render()).character_state.mounted")
        dismounted = True
        b.click("hud.action.inventory")
        b.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')")
    b.click(f"inventory.bag.{item['index']}", secondary=True)
    b.wait("JSON.parse(window.xlqy_render()).semantic_ids.includes('inventory.item-menu.action.0')")
    b.click("inventory.item-menu.action.0")
    b.wait(
        "(()=>{const r=JSON.parse(window.xlqy_render());return r.map_name==='试炼幻境'"
        "&&r.map.ready&&r.map.background.ready&&r.player.sprite_drawn"
        "&&r.actor_sprites.failed===0;})()"
    )
    b.ready()
    return {
        "used": True,
        "slot": item["index"],
        "dismounted": dismounted,
        "mounted_rejection": mounted_rejection,
    }


def create_character(b, account):
    b.wait("window.xlqy_ready===true && document.visibilityState==='visible'")
    b.websocket_preflight()
    b.forget_remembered_login()
    b.click('session.login.clear')
    for identifier, value in [('account', account), ('password', 'playpass')]:
        b.click('session.login.' + identifier)
        for character in value:
            b.pw('press', character)
    b.register(account, "playpass")
    b.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    b.click('session.character-select.create')
    b.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    b.click('session.character-create.choice.taoist-female')
    b.click('session.character-create.name')
    for character in character_name(account):
        b.pw('press', character)
    b.click('session.character-create.confirm')
    b.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    b.ready()


def character_name(account):
    """Derive a stable source-valid 14-character name from any account text."""
    return 'Tr' + hashlib.sha256(account.encode('utf-8')).hexdigest()[:12]


def walk(b, x, y):
    b.ev('window.xlqy_cmd(' + json.dumps(f'walk {x} {y}') + ');true')
    b.wait(f"(()=>{{let p=JSON.parse(window.xlqy_render()).player;return !p.moving&&!p.path_waiting&&Math.abs(p.confirmed[0]-{x})<40&&Math.abs(p.confirmed[1]-{y})<24}})()")


def find_chest(b, name):
    return b.ev("(()=>{let r=JSON.parse(window.xlqy_render()),e=r.entities.filter(e=>e.name===" + json.dumps(name) + "&&e.state!==8&&!r.entities.some(other=>other.id!==e.id&&other.kind==='enemy'&&other.state!==8&&Math.abs(other.screen_x-e.screen_x)<64&&Math.abs(other.screen_y-e.screen_y)<32)).sort((a,b)=>(a.screen_x*a.screen_x+4*a.screen_y*a.screen_y)-(b.screen_x*b.screen_x+4*b.screen_y*b.screen_y))[0];if(!e)throw Error('missing unobstructed live chest');return {id:e.id,x:e.authoritative_world_x,y:e.authoritative_world_y};})()")


def wait_chest_clear(b, chest):
    b.wait("(()=>{const r=JSON.parse(window.xlqy_render()),e=r.entities.find(e=>e.id===" + json.dumps(chest['id']) + ");return e&&!r.entities.some(other=>other.id!==e.id&&other.kind==='enemy'&&other.state!==8&&Math.abs(other.screen_x-e.screen_x)<64&&Math.abs(other.screen_y-e.screen_y)<32);})()")


def click_chest(b, chest):
    wait_chest_clear(b, chest)
    seq = b.ev('JSON.parse(window.xlqy_render()).last_action_seq')
    x, y = b.ev("(()=>{let r=JSON.parse(window.xlqy_render()),e=r.entities.find(e=>e.id===" + json.dumps(chest['id']) + "),c=document.querySelector('#game').getBoundingClientRect(),s=Math.min(c.width/800,c.height/600);if(!e)throw Error('chest not visible');return [Math.round(c.left+c.width/2+e.screen_x*s),Math.round(c.top+c.height/2+(e.screen_y-12)*s)]})()")
    b.pw('hover-at', str(x), str(y))
    b.ev('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
    b.pw('click-at', str(x), str(y))
    b.wait(f'JSON.parse(window.xlqy_render()).last_action_seq>{seq}')
    actual = b.ev('JSON.parse(window.xlqy_render()).last_action')
    assert actual['target_id'] == chest['id'], {'expected': chest, 'actual': actual}


def require_earth_keys(b):
    # 藏珍阁 no longer sells treasure keys (2026-11-22): the fixture character
    # must already hold two 土宝箱钥匙 from play (today's 五行 key of the 20/60
    # 活跃度宝箱 on a 土 day, or monster drops). The script never grants them.
    held = quantity(observe(b), '土宝箱钥匙')
    assert held == 2, f'fixture needs exactly 2 土宝箱钥匙, has {held}'


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--work-dir', type=Path, required=True)
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--url', required=True)
    p.add_argument('--account', required=True)
    p.add_argument('--create-character', action='store_true')
    p.add_argument('--missing-only', action='store_true')
    p.add_argument('--enter-trial-with-starter-scroll', action='store_true')
    args = p.parse_args()
    assert not args.out.exists(), 'preserve prior evidence'
    # Screenshots are written before the final report. Materialize the exact
    # evidence directory before any game mutation so a successful screenshot
    # cannot abort an otherwise valid chest sequence halfway through.
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    b = GameBrowser(args.work_dir)
    report = {'account': args.account, 'status': 'running', 'cases': []}
    try:
        # Arrange: real login; all visible actor assets are a prerequisite.
        b.pw('open', args.url)
        if args.create_character:
            create_character(b, args.account)
        else:
            b.login(args.account)
        b.ready()
        if args.enter_trial_with_starter_scroll:
            report['setup'] = enter_trial_with_starter_scroll(b)
        assert b.ev('JSON.parse(window.xlqy_render()).map_name') == '试炼幻境'
        # Chest-only fixture cleanup is valid after another scenario. Requiring
        # an unrelated enemy here caused the test to abort before any treasure
        # input even though every visible actor and chest sprite was healthy.
        assert b.ev("JSON.parse(window.xlqy_render()).entities.some(e=>e.kind==='task'&&e.name.includes('宝箱')&&e.state!==8)"), 'expected a visible live treasure chest'
        chest = find_chest(b, '一级宝箱')
        walk(b, chest['x'], chest['y'] - 32)
        before = observe(b)
        assert quantity(before, '一级宝箱钥匙') == 0
        # Act
        click_chest(b, chest)
        # Assert: visible Chinese feedback, no preparation and no inventory change.
        b.wait("JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id.startsWith('hud.system-log.')&&n.paint.some(p=>p.value?.includes('需要『一级宝箱钥匙』才能打开宝箱')))")
        rejected = observe(b)
        assert rejected['last']['ability'] == '打开宝箱', rejected['last']
        assert rejected['cast'] is None and rejected['inventory'] == before['inventory']
        report['cases'].append({'missing_key': rejected})
        if not args.missing_only:
            # Arrange: two 土宝箱钥匙 earned in play (no cash-shop key page).
            require_earth_keys(b)
            chest = find_chest(b, '土宝箱')
            walk(b, chest['x'], chest['y'] - 32)
            before = observe(b)
            # Act: start, observe the real bar/pose, then normal movement cancels.
            click_chest(b, chest)
            b.wait("JSON.parse(window.xlqy_render()).cast_preparation?.skill_name==='打开宝箱'")
            preparing = observe(b)
            assert preparing['cast']['duration_ms'] == 5000
            assert preparing['cast']['actor_action'] == '采集'
            assert preparing['player']['action'] == '采集', preparing['player']
            assert any(n['id'] == 'hud.cast' for n in preparing['labels'])
            b.pw('screenshot', '--filename', str(args.out.with_suffix('.preparing.png')))
            walk(b, chest['x'] + 96, chest['y'] - 64)
            b.wait('JSON.parse(window.xlqy_render()).cast_preparation===null')
            cancelled = observe(b)
            assert cancelled['inventory'] == before['inventory']
            assert all(
                line['text'] != 'interrupted-by-movement'
                for line in cancelled['chat']
            ), cancelled['chat']
            report['cases'].append({'cancelled': cancelled, 'preparing': preparing})

            # Arrange
            chest = find_chest(b, '土宝箱')
            walk(b, chest['x'], chest['y'] - 32)
            before = observe(b)
            report['opening_baseline'] = before
            # Act
            click_chest(b, chest)
            b.wait("(()=>{let r=JSON.parse(window.xlqy_render());return r.last_action?.ability==='打开宝箱'&&r.last_action?.result==='hit'&&r.cast_preparation===null})()")
            # Assert: exact key decrement and closed entity, not merely an accepted command.
            opened = observe(b)
            assert quantity(opened, '土宝箱钥匙') == 1
            assert opened['character']['exp'] - before['character']['exp'] >= 600000
            assert opened['character']['numen'] - before['character']['numen'] >= 60000
            assert opened['character']['gold'] - before['character']['gold'] == 60000
            assert any(
                line['text'].endswith('打开土宝箱获得60万经验6万元神6万仙币')
                for line in opened['chat']
            ), opened['chat']
            b.wait('JSON.parse(window.xlqy_render()).entities.some(e=>e.id===' + json.dumps(chest['id']) + '&&e.state===8)')
            report['cases'].append({'opened': opened})
            # Act: a second click must not spend the remaining key or award again.
            click_chest(b, chest)
            b.wait("JSON.parse(window.xlqy_render()).last_action?.reason==='宝箱已经打开'")
            duplicate = observe(b)
            assert stable_inventory(duplicate) == stable_inventory(opened)
            assert stable_character(duplicate) == stable_character(opened)
            report['cases'].append({'repeat_rejected': duplicate})
            # Act: persistent inventory survives a real reconnect.
            b.login(args.account)
            reloaded = observe(b)
            assert stable_inventory(reloaded) == stable_inventory(opened)
            assert stable_character(reloaded) == stable_character(opened)
            report['cases'].append({'relogin': reloaded})
            b.click('hud.action.inventory')
            b.pw('screenshot', '--filename', str(args.out.with_suffix('.inventory.png')))
        report['status'] = 'passed'
    except Exception as error:
        failure = observe(b)
        failure['entities'] = b.ev(
            "JSON.parse(window.xlqy_render()).entities.map(e=>({id:e.id,name:e.name,kind:e.kind,state:e.state,screen_x:e.screen_x,screen_y:e.screen_y,x:e.authoritative_world_x,y:e.authoritative_world_y}))"
        )
        report.update(status='failed', error=str(error), failure=failure)
        raise
    finally:
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        try:
            b.pw('close')
        except RuntimeError:
            pass
        print(json.dumps({'status': report['status'], 'cases': len(report['cases'])}))


if __name__ == '__main__':
    main()
