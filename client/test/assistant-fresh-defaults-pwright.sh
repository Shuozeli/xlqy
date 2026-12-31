#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_GAME_URL:?set XLQY_GAME_URL to the fresh-defaults Web route}"
: "${XLQY_ASSET_BASE:?set XLQY_ASSET_BASE to the isolated server HTTP origin}"

server_port=${XLQY_SERVER_PORT:-14573}
output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-fresh-defaults-pwright/latest}
if [[ $output_dir != /* ]]; then
  output_dir="$PWD/$output_dir"
fi
state_root="$output_dir/pwright-state-$$"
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
  local extra=${1:-}
  printf '%s?server-port=%s&asset-base=%s&debug-simulation=1%s' \
    "$XLQY_GAME_URL" \
    "$server_port" \
    "$(jq -rn --arg value "$XLQY_ASSET_BASE" '$value|@uri')" \
    "$extra"
}

wait_game_ready() {
  wait_for "(() => {
    const r = JSON.parse(window.xlqy_render());
    return window.xlqy_ready === true
      && JSON.parse(window.xlqy_session_state()).screen === 'Game'
      && r.frame_rendered === true
      && r.map?.ready === true
      && r.map?.background?.failed === 0
      && r.map?.background?.loaded === r.map?.background?.expected
      && r.map?.textures?.failed === 0
      && r.player?.sprite_drawn === true
      && r.actor_sprites?.failed === 0
      && r.actor_sprites?.loaded === r.actor_count
      && r.assistant_status_ui?.synchronized === true
      && r.assistant_config_ui?.initialized === true;
  })()"
}

capture_config() {
  value "JSON.stringify(JSON.parse(window.xlqy_render()).assistant_config_ui)"
}

assert_source_defaults() {
  jq -e '
    .config_version == 13 and
    .server_revision == 0 and
    ([.saved_activities[] | .kind] == ["combat","pickup","gather","mine","skin"]) and
    all(.saved_activities[]; .enabled == true) and
    all(.saved_activities[] | select(.kind != "skin"); .name_filter_enabled == false) and
    (.saved_activities[] | select(.kind == "skin") | .name_filter_enabled) == null and
    (.saved_attack_skills | length) == 6 and
    ([.saved_attack_skills[].quick_slot] == [0,1,2,3,4,5]) and
    all(.saved_attack_skills[]; .disabled == false and .skill_id == "" and .min_interval_ms == 3000) and
    (.saved_support_skills | length) == 4 and
    ([.saved_support_skills[].quick_slot] == [6,7,8,9]) and
    all(.saved_support_skills[]; .disabled == false and .skill_id == "" and .min_interval_ms == 30000) and
    .saved_medicine.enabled == true and
    all([.saved_medicine.life,.saved_medicine.thew,.saved_medicine.mana,.saved_medicine.pet_life][];
      .enabled == false and .threshold_percent == 50 and .interval_seconds == 2 and .item_name == "") and
    .saved_meditation.enabled == true and
    all([.saved_meditation.life,.saved_meditation.thew,.saved_meditation.mana,.saved_meditation.pet_life][];
      .enabled == true and .threshold_percent == 20) and
    .saved_escape == {enabled:true,green:true,blue:true,purple:true,gold:true} and
    .saved_auto_mount == true and
    .saved_chat == {enabled:true,channel:0,interval_seconds:60,lines:[]} and
    .saved_auto_team == true and
    .saved_auto_open_package == true and
    .saved_auto_repair == true and
    .saved_efficiency == {enabled:true,interval_seconds:60}
  ' >/dev/null
}

cleanup() {
  pw close >/dev/null 2>&1 || true
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
trap cleanup EXIT

run_id="$(date +%s)-$$-$RANDOM"
compact_id=${run_id//-/}
account="afd${compact_id: -9}"
character="Afd${compact_id: -8}"
password=playpass

# Arrange: a genuinely empty account exercises registration and source creation.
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
wait_for "JSON.parse(window.xlqy_session_state()).characters.length === 0"
click_semantic session.character-select.create
wait_for "JSON.parse(window.xlqy_session_state()).screen === 'CharacterCreate'"
click_semantic session.character-create.choice.taoist-male
click_semantic session.character-create.name
type_canvas "$character"

# Act: the ordinary CreateChar path applies source first-open assistant defaults.
click_semantic session.character-create.confirm
wait_game_ready
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return r.hud?.name === '${character}' && r.character_state?.level === 80 && r.character_state?.asc_class === 3; })()"
created=$(capture_config)
assert_source_defaults <<<"$created"

# Assert the actual source-style window paints the configured basic and skill pages.
pw press k >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '基本设置'"
pw screenshot --filename "$output_dir/created-basic.png" >/dev/null
click_semantic assistant.tab.技能助手
wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '技能助手'"
wait_for "(() => { const ids=JSON.parse(window.xlqy_render()).semantic_ids ?? []; return [0,1,2,3,4,5].every(i=>ids.includes('assistant.skill.attack.'+i+'.select')) && [0,1,2,3].every(i=>ids.includes('assistant.skill.buff.'+i+'.select')); })()"
pw screenshot --filename "$output_dir/created-skills.png" >/dev/null

# Reconnect from a new page and prove the authoritative defaults persisted.
pw close >/dev/null
auth="&account=$(jq -rn --arg value "$account" '$value|@uri')&password=${password}&char=$(jq -rn --arg value "$character" '$value|@uri')"
pw open "$(game_url "$auth")" >/dev/null
wait_game_ready
reloaded=$(capture_config)
assert_source_defaults <<<"$reloaded"
pw press k >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
click_semantic assistant.tab.技能助手
wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '技能助手'"
pw screenshot --filename "$output_dir/reloaded-skills.png" >/dev/null

jq -n \
  --arg account "$account" \
  --arg character "$character" \
  --argjson created "$created" \
  --argjson reloaded "$reloaded" \
  '{
    passed: true,
    scenario: "source first-open assistant defaults survive real register/create/reconnect",
    account: $account,
    character: $character,
    created: $created,
    reloaded: $reloaded,
    unchanged_after_reconnect: ($created == $reloaded)
  }' > "$output_dir/report.json"

echo "$output_dir/report.json"
