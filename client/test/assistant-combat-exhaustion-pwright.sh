#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_GAME_URL:?set XLQY_GAME_URL to the Web game route}"
: "${XLQY_ASSET_BASE:?set XLQY_ASSET_BASE to the isolated server HTTP origin}"

server_port=${XLQY_SERVER_PORT:-14643}
output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-combat-exhaustion-pwright/latest}
if [[ $output_dir != /* ]]; then
  output_dir="$PWD/$output_dir"
fi
[[ ! -e $output_dir ]] || { echo "preserve existing evidence: $output_dir" >&2; exit 1; }
state_root="$output_dir/pwright-state"
mkdir -p "$state_root"

pw() {
  (cd "$state_root" && pwright --cdp "$xlqy_cdp_url" "$@")
}

value() {
  pw eval "$1" | jq -r .
}

wait_for() {
  pw wait-until "$1" --timeout "${XLQY_READY_TIMEOUT_MS:-180000}" >/dev/null
}

point() {
  local semantic_id=$1
  value "(() => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find(entry => entry.id === '${semantic_id}');
    if (!node?.visible || !node.rect) throw new Error('missing ${semantic_id}');
    if (node.interaction === 'disabled') throw new Error('disabled ${semantic_id}');
    const canvas = document.querySelector('#game').getBoundingClientRect();
    const scale = Math.min(canvas.width / 800, canvas.height / 600);
    return [
      Math.round(canvas.left + (canvas.width - 800 * scale) / 2
        + ((node.rect.x + node.rect.width / 2) / 100) * scale),
      Math.round(canvas.top + (canvas.height - 600 * scale) / 2
        + ((node.rect.y + node.rect.height / 2) / 100) * scale),
    ];
  })()"
}

click_semantic() {
  local coordinates x y
  coordinates=$(point "$1")
  x=$(jq -r '.[0]' <<<"$coordinates")
  y=$(jq -r '.[1]' <<<"$coordinates")
  pw hover-at "$x" "$y" >/dev/null
  pw click-at "$x" "$y" >/dev/null
}

type_canvas() {
  local text=$1 index
  for ((index = 0; index < ${#text}; index++)); do
    pw press "${text:index:1}" >/dev/null
  done
}

game_url() {
  printf '%s?server-port=%s&asset-base=%s&debug-simulation=1' \
    "$XLQY_GAME_URL" \
    "$server_port" \
    "$(jq -rn --arg value "$XLQY_ASSET_BASE" '$value|@uri')"
}

server_clock() {
  local command=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-${command//\//-}.txt" -w '%{http_code}' \
    -X POST "${XLQY_ASSET_BASE}/debug/simulation/${command}")
  [[ $status == 204 ]]
}

resume_on_exit=false
cleanup() {
  local exit_code=$?
  if [[ $exit_code -ne 0 ]]; then
    pw eval "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { session:JSON.parse(window.xlqy_session_state()), assistant:r.assistant_status_ui, config:r.assistant_config_ui, player:r.player, hud:r.hud, target:(r.entities ?? []).find(e=>e.id==='${target_id:-}') ?? null, gate:{map:r.map,player_sprite_drawn:r.player?.sprite_drawn,actor_sprites:r.actor_sprites} }; })())" \
      > "$output_dir/failure-state.json" 2>/dev/null || true
    pw screenshot --filename "$output_dir/failure.png" >/dev/null 2>&1 || true
  fi
  if [[ $resume_on_exit == true ]]; then
    curl -sS -o /dev/null -X POST "${XLQY_ASSET_BASE}/debug/simulation/resume" || true
  fi
  pw close >/dev/null 2>&1 || true
  trap - EXIT
  exit "$exit_code"
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
trap cleanup EXIT

run_id="$(date +%s)-$$-$RANDOM"
compact_id=${run_id//-/}
account="ace${compact_id: -9}"
character="Ace${compact_id: -8}"
password=playpass
target_name=八卦极冰阵
skill_id=道家/符术/001
advance_ms=1000

# Arrange: create an isolated real account, then use only debug world fixtures;
# assistant configuration/start still travel through the ordinary FlatBuffers
# control plane and visible source-style HUD controls.
pw open "$(game_url)" >/dev/null
# Forget any remembered login (8de01aa43 记住登录状态) left in the shared
# Chrome profile, so the page shows the typed-login screen.
wait_for "window.xlqy_ready === true"
pw eval "(()=>{const k=['xlqy.remembered-login','xlqy.remembered-account'];const p=k.filter(x=>localStorage.getItem(x)!==null);k.forEach(x=>localStorage.removeItem(x));if(p.length){window.__xlqy_forgot_login=true;location.reload();}return p.length;})()" >/dev/null
wait_for "!window.__xlqy_forgot_login && window.xlqy_ready === true"
wait_for "window.xlqy_ready === true && JSON.parse(window.xlqy_session_state()).screen === 'Login'"
click_semantic session.login.clear
click_semantic session.login.account
type_canvas "$account"
click_semantic session.login.password
type_canvas "$password"
click_semantic session.login.tab.register
for field in account:"$account" qq:1008611 password:"$password" password2:"$password"; do
  wait_for "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.login.reg.'+'${field%%:*}'&&n.rect)"
  click_semantic "session.login.reg.${field%%:*}"
  type_canvas "${field#*:}"
done
click_semantic session.login.reg.submit
wait_for "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.login.submit'&&n.rect)"
click_semantic session.login.submit
wait_for "JSON.parse(window.xlqy_session_state()).screen === 'CharacterSelect'"
click_semantic session.character-select.create
wait_for "JSON.parse(window.xlqy_session_state()).screen === 'CharacterCreate'"
click_semantic session.character-create.choice.taoist-male
click_semantic session.character-create.name
type_canvas "$character"
click_semantic session.character-create.confirm
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && JSON.parse(window.xlqy_session_state()).screen === 'Game' && r.frame_rendered === true && r.map?.ready === true && r.map.background?.failed === 0 && r.map.textures?.failed === 0 && r.player?.sprite_drawn === true && r.actor_sprites?.failed === 0 && r.assistant_status_ui?.synchronized === true && r.assistant_config_ui?.initialized === true; })()"

value "window.xlqy_cmd('setupskill ${skill_id} 1'); true" >/dev/null
wait_for "JSON.parse(window.xlqy_render()).hud?.quick_skill_ids?.[0] === '${skill_id}'"
# Fresh characters begin inside Hangzhou's source safe city. Move through the
# ordinary client/server navigation path to the established combat-fixture
# point before creating an enemy; auto-combat must not bypass city exclusion.
value "window.xlqy_cmd('walk 7200 5488'); true" >/dev/null
wait_for "(() => { const p=JSON.parse(window.xlqy_render()).player; return Math.abs(p.confirmed[0]-7200) <= 512 && Math.abs(p.confirmed[1]-5488) <= 256 && p.moving === false && p.route_destination == null; })()"
player_position=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).player.confirmed)")
spawn_x=$(( $(jq -r '.[0]' <<<"$player_position") + 96 ))
spawn_y=$(jq -r '.[1]' <<<"$player_position")
fixture_status=$(curl -sS -o "$output_dir/combat-showcase.txt" -w '%{http_code}' \
  -X POST --get \
  --data-urlencode "map=杭州城" \
  --data-urlencode "name=${target_name}" \
  --data-urlencode "x=${spawn_x}" \
  --data-urlencode "y=${spawn_y}" \
  --data-urlencode "count=1" \
  --data-urlencode "reset=true" \
  "${XLQY_ASSET_BASE}/debug/simulation/combat/showcase")
if [[ $fixture_status != 204 ]]; then
  echo "combat showcase fixture failed with HTTP $fixture_status" >&2
  exit 1
fi
target_id="entity/npc-spawn/debug-combat-showcase/${target_name}/000"
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const e=(r.entities ?? []).find(e=>e.id==='${target_id}'); const [x,y]=r.player.confirmed; return e?.hp > 0 && e.rendered_as === 'sprite' && r.actor_sprites?.failed === 0 && Math.abs(e.authoritative_world_x-x) <= 400 && Math.abs(e.authoritative_world_y-y) <= 300; })()"

# Reduce the profile to combat, then replace the debug command's narrow source
# name filter through the current source-style filter Memo and save button.
value "window.xlqy_cmd('assistantconfigcombat'); true" >/dev/null
wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision >= 1 && c.saved_activities.length === 1 && c.saved_activities[0].kind === 'combat'; })()"
pw press k >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
click_semantic assistant.tab.过滤助手
wait_for "(() => (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? []).some(node => node.id === 'assistant.filters.4.lines' && node.visible))()"
click_semantic assistant.filters.4.lines
pw press Meta+a >/dev/null
pw type "$target_name" >/dev/null
wait_for "(() => { const a=JSON.parse(window.xlqy_render()).assistant_config_ui.draft_activities.find(a=>a.kind==='combat'); return a?.name_filter_enabled === true && a?.include_exact_names?.length === 1 && a.include_exact_names[0] === '${target_name}'; })()"
revision=$(value "JSON.parse(window.xlqy_render()).assistant_config_ui.server_revision")
click_semantic assistant.save
wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; const a=c.saved_activities.find(a=>a.kind==='combat'); return c.server_revision > ${revision} && c.saving === false && c.dirty === false && a?.include_exact_names?.length === 1 && a.include_exact_names[0] === '${target_name}'; })()"

server_clock pause
resume_on_exit=true
baseline_seq=$(value "JSON.parse(window.xlqy_render()).last_action_seq ?? 0")
pw press Control+k >/dev/null
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === true"

# Act: advance the source clock in one-second steps so a route cannot skip a
# waypoint; the saved three-second slot and this skill's cooldown remain real.
# Collect released cast IDs incrementally because the browser presentation log
# is intentionally bounded. Stop only after the assistant drops the live lease.
released='[]'
observed_target=false
exhausted=false
lease_samples=0
for _ in {1..240}; do
  server_clock advance/$advance_ms
  sleep 0.05
  current=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); const e=(r.entities ?? []).find(e=>e.id==='${target_id}'); return { target_id:r.assistant_status_ui?.target_entity_id ?? '', target:e ?? null, releases:(r.skill_presentation_events ?? []).filter(event=>event.kind==='released' && event.skill_id==='${skill_id}').map(event=>event.cast_id) }; })())")
  printf '%s\n' "$current" >> "$output_dir/observations.jsonl"
  released=$(jq -cn --argjson before "$released" --argjson current "$current" '$before + $current.releases | unique')
  if [[ $(jq -r '.target_id == "'"${target_id}"'"' <<<"$current") == true ]]; then
    observed_target=true
    lease_samples=$((lease_samples + 1))
  fi
  release_count=$(jq 'length' <<<"$released")
  if [[ $observed_target == true && $lease_samples -ge 50 && $(jq -r '.target_id == ""' <<<"$current") == true ]]; then
    exhausted=true
    break
  fi
done

# Assert: source m_AttackCount combines issued attacks with failed DoRun calls;
# it does not mean 50 released cast animations. The natural browser run must
# retain the lease for at least 50 sampled callbacks and release at least one
# real skill before dropping it. The 1,000,000-life source actor remains
# authoritative and visible. Five later callbacks prove the suppression is
# persistent for this assistant run rather than a one-frame gap.
if [[ $observed_target != true ]]; then
  echo "assistant never leased the requested combat target" >&2
  exit 1
fi
if [[ $exhausted != true ]]; then
  echo "assistant did not exhaust the live target after 50 source-style lease samples" >&2
  exit 1
fi
release_count=$(jq 'length' <<<"$released")
if [[ $lease_samples -lt 50 ]]; then
  echo "expected at least 50 lease samples before exhaustion, observed $lease_samples" >&2
  exit 1
fi
if [[ $release_count -lt 1 ]]; then
  echo "assistant exhausted the target without releasing a real combat skill" >&2
  exit 1
fi
before_quiet_count=$release_count
for _ in {1..5}; do
  server_clock advance/$advance_ms
  sleep 0.05
  current=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); const e=(r.entities ?? []).find(e=>e.id==='${target_id}'); return { target_id:r.assistant_status_ui?.target_entity_id ?? '', target:e ?? null, releases:(r.skill_presentation_events ?? []).filter(event=>event.kind==='released' && event.skill_id==='${skill_id}').map(event=>event.cast_id) }; })())")
  released=$(jq -cn --argjson before "$released" --argjson current "$current" '$before + $current.releases | unique')
  if [[ $(jq -r '.target_id == ""' <<<"$current") != true ]]; then
    echo "exhausted combat target was reacquired" >&2
    exit 1
  fi
  if [[ $(jq -r '.target != null and .target.hp > 0' <<<"$current") != true ]]; then
    echo "source actor disappeared or died instead of remaining authoritative" >&2
    exit 1
  fi
done
if [[ $(jq 'length' <<<"$released") != "$before_quiet_count" ]]; then
  echo "new casts were released after target exhaustion" >&2
  exit 1
fi

pw screenshot --filename "$output_dir/assistant-combat-exhausted.png" >/dev/null
final=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { assistant:r.assistant_status_ui, target:(r.entities ?? []).find(e=>e.id==='${target_id}') ?? null, action_history:JSON.parse(window.xlqy_action_history(${baseline_seq})), gate:{map:r.map,player_sprite_drawn:r.player?.sprite_drawn,actor_sprites:r.actor_sprites} }; })())")

jq -n \
  --arg account "$account" \
  --arg character "$character" \
  --arg target_id "$target_id" \
  --argjson lease_samples "$lease_samples" \
  --argjson released_cast_ids "$released" \
  --argjson final "$final" \
  '{
    passed: true,
    scenario: "source m_AttackCount 50 mixed attack and DoRun exhaustion is per-assistant",
    account: $account,
    character: $character,
    target_id: $target_id,
    source_callback_samples_with_lease: $lease_samples,
    released_cast_count: ($released_cast_ids | length),
    released_cast_ids: $released_cast_ids,
    final: $final
  }' > "$output_dir/report.json"

server_clock resume
resume_on_exit=false
echo "$output_dir/report.json"
