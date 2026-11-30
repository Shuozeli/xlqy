"""New-account real input: combat allocation, life rejection/tooltip, persistence."""
import argparse
import importlib.util
import json
from pathlib import Path
import uuid

from gameplay_browser import GameBrowser


def record(browser):
    return browser.ev("(()=>{let r=JSON.parse(window.xlqy_render());return {last:r.last_action,skills:r.test_character.skill_levels,player:r.player,chat:r.chat,ui:JSON.parse(window.xlqy_ui_state()),trace:r.ui_trace.nodes.filter(n=>n.id.startsWith('skills.')||n.id.startsWith('hud.system-log.')),wasm:performance.getEntriesByType('resource').map(r=>r.name).filter(n=>n.endsWith('.wasm'))};})()")


def label(browser, identifier):
    return browser.ev("JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id===" + json.dumps(identifier) + ").paint[0].value")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--work-dir', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    assert not args.out.exists(), 'preserve earlier test evidence'
    browser = GameBrowser(args.work_dir)
    spec = importlib.util.spec_from_file_location('starter', Path(__file__).with_name('starter-pwright.py'))
    starter = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(starter)
    account = 'sf' + uuid.uuid4().hex[:8]
    report = {'account': account, 'status': 'running', 'cases': []}
    try:
        # Arrange: real registration and source-script character creation.
        starter.create(browser, 'warrior-male', account)
        browser.click('hud.action.skill')
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")
        assert label(browser, 'skills.fight-points') == '80'
        # Act: allocate exactly one combat point with the original right click.
        browser.click('skills.icon.释家/武道/001', secondary=True)
        # Assert: authoritative level + matching visible remaining points.
        browser.wait("JSON.parse(window.xlqy_render()).test_character.skill_levels.some(x=>x[0]==='释家/武道/001'&&x[1]===2)")
        assert label(browser, 'skills.fight-points') == '79'
        report['cases'].append({'combat_upgrade': record(browser)})

        # Arrange: level-one mining with zero proficiency, 80 life points.
        browser.click('skills.tab.3')
        assert label(browser, 'skills.life-points') == '80'
        # Act: request allocation through a real right click.
        browser.click('skills.icon.生活/挖矿', secondary=True)
        browser.wait("JSON.parse(window.xlqy_render()).last_action?.reason==='Need 400 proficiency'")
        # Assert: rejection must be visible; debug ActionResult alone is not a pass.
        browser.wait("JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id.startsWith('hud.system-log.')&&n.paint.some(p=>p.value?.includes('熟练度不足，需要 400 点熟练度')))")
        state = record(browser)
        tooltip = [p['value'] for n in state['trace'] if n['id'].startswith('skills.tooltip.line.') for p in n['paint'] if 'value' in p]
        assert '熟练度 0/400' in tooltip, tooltip
        assert not any('ANY' in line for line in tooltip), tooltip
        assert dict(state['skills'])['生活/挖矿'] == 1
        assert label(browser, 'skills.life-points') == '80'
        report['cases'].append({'life_rejection': state})

        # Act: a life skill is not a pickable combat spell.
        browser.click('skills.icon.生活/挖矿')
        # Assert
        assert browser.ev('JSON.parse(window.xlqy_ui_state()).picked_skill') is None
        report['cases'].append({'life_not_combat_spell': True})

        # Act: real disconnect and login; no fixture patching or client mutation.
        browser.login(account)
        browser.click('hud.action.skill')
        browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes('Skill')")
        # Assert: success persisted, rejection spent neither rank nor points.
        reloaded = record(browser)
        assert dict(reloaded['skills'])['释家/武道/001'] == 2
        assert dict(reloaded['skills'])['生活/挖矿'] == 1
        assert label(browser, 'skills.fight-points') == '79'
        assert label(browser, 'skills.life-points') == '80'
        report['cases'].append({'relogin': reloaded})
        report['status'] = 'passed'
    except Exception as error:
        report.update(status='failed', error=str(error), failure=record(browser))
        raise
    finally:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
        print(json.dumps({'status': report['status'], 'cases': len(report['cases'])}))


if __name__ == '__main__':
    main()
