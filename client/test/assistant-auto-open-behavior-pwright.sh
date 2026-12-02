#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_PLAYER_URL:?set XLQY_PLAYER_URL to the isolated auto-open player URL}"
: "${XLQY_SIMULATION_URL:?set XLQY_SIMULATION_URL to the debug simulation HTTP origin}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-auto-open-behavior-pwright/latest}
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
  pw wait-until "$1" --timeout "${XLQY_READY_TIMEOUT_MS:-120000}" >/dev/null
}

point() {
  local semantic_id=$1
  value "(() => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find(entry => entry.id === '${semantic_id}');
    if (!node?.visible || !node.rect) throw new Error('missing ${semantic_id}');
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
  local coordinates
  coordinates=$(point "$1")
  pw hover-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
  pw click-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
}

open_assistant() {
  if [[ $(value "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')") != true ]]; then
    pw press k >/dev/null
  fi
  wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
  if [[ $(value "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab") != 基本设置 ]]; then
    click_semantic assistant.tab.基本设置
  fi
  wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '基本设置'"
}

server_clock() {
  local command=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-${command//\//-}.txt" -w '%{http_code}' \
    -X POST "${XLQY_SIMULATION_URL}/debug/simulation/${command}")
  [[ $status == 204 ]]
}

advance_second() {
  server_clock advance/1000
  sleep 0.05
}

cleanup() {
  local status=$?
  if [[ $status -ne 0 ]]; then
    pw eval "JSON.stringify({
      location: window.location.href,
      ready: window.xlqy_ready ?? null,
      session: typeof window.xlqy_session_state === 'function'
        ? JSON.parse(window.xlqy_session_state()) : null,
      render: typeof window.xlqy_render === 'function'
        ? JSON.parse(window.xlqy_render()) : null,
      actions: typeof window.xlqy_action_history === 'function'
        ? JSON.parse(window.xlqy_action_history(0)) : null,
    })" >"$output_dir/failure-state.json" 2>"$output_dir/failure-state.stderr" || true
    pw screenshot --filename "$output_dir/failure.png" >/dev/null 2>&1 || true
  fi
  pw close >/dev/null 2>&1 || true
  return "$status"
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
pw open "$XLQY_PLAYER_URL" >/dev/null
trap cleanup EXIT

# Arrange: require the complete rendered world plus the actual source package
# and its icon. A package reward must not already occupy the cursor.
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && r.frame_rendered === true && r.map?.ready === true && r.map.background?.failed === 0 && r.map.background?.loaded === r.map.background?.expected && r.map.textures?.failed === 0 && r.player?.sprite_drawn === true && r.actor_sprites?.failed === 0 && r.actor_sprites?.loaded === r.actor_count && r.assistant_status_ui?.synchronized === true && r.assistant_config_ui?.initialized === true && r.assistant_config_ui?.config_version === 13; })()"
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state?.bag?.find(entry => entry.index === 0); return item?.name === '小破包' && item.quantity === 1 && Boolean(item.icon) && r.inventory_state.cursor === null; })()"
pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state.bag.find(entry => entry.index === 0); const icon=r.ui_trace.nodes.find(node => node.id === 'inventory.bag.0.icon'); return icon?.visible === true && icon.components?.image_asset_state === 'Loaded' && icon.paint?.some(paint => paint.asset_id === item.icon); })()"
before=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { package:r.inventory_state.bag.find(entry => entry.index === 0), cursor:r.inventory_state.cursor, running:r.assistant_status_ui.running, action_history:JSON.parse(window.xlqy_action_history(0)), gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")
pw screenshot --filename "$output_dir/auto-open-before.png" >/dev/null
pw press e >/dev/null
wait_for "!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"

# Act: save the source basic-page flag while stopped. Two admitted seconds must
# not consume the package until the visible Start button is used.
open_assistant
config=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).assistant_config_ui)")
revision=$(jq -r '.server_revision' <<<"$config")
if [[ $(jq -r '.saved_auto_open_package' <<<"$config") != true ]]; then
  click_semantic assistant.auto-open-package.master
  wait_for "JSON.parse(window.xlqy_render()).assistant_config_ui.draft_auto_open_package === true"
  click_semantic assistant.save
  wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision > ${revision} && c.saving === false && c.dirty === false && c.saved_auto_open_package === true; })()"
fi
wait_for "JSON.parse(window.xlqy_render()).assistant_config_ui.saved_auto_open_package === true"
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"
advance_second
advance_second
stopped=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { package:r.inventory_state.bag.find(entry => entry.index === 0), cursor:r.inventory_state.cursor, action_history:JSON.parse(window.xlqy_action_history(0)) }; })())")
if [[ $(jq -r '.package.name == "小破包" and .package.quantity == 1 and .cursor == null and ([.action_history.events[] | select(.kind == "item_use")] | length == 0)' <<<"$stopped") != true ]]; then
  echo 'auto-open ran while the assistant was stopped' >&2
  exit 1
fi

open_assistant
wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.start')"
click_semantic assistant.start
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === true"
opened=false
for _ in {1..5}; do
  advance_second
  if [[ $(value "(() => { const r=JSON.parse(window.xlqy_render()); const used=JSON.parse(window.xlqy_action_history(0)).events.some(event => event.kind === 'item_use' && event.result === 'accepted' && event.item_name === '小破包' && event.quantity === 1); return !r.inventory_state.bag.some(entry => entry.name === '小破包') && r.inventory_state.bag.some(entry => entry.name !== '小破包') && used; })()") == true ]]; then
    opened=true
    break
  fi
done
[[ $opened == true ]]

# Assert: the normal UseItem route consumes the package, creates exactly one
# source reward, and reports one named use in assistant stats. Since
# 0e0079a07 a reward takes the source receive path (AddSpcItem -> m_PickItem):
# it goes into the bag and only a full bag leaves it on the cursor.
reward=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { ...r.inventory_state.bag.find(entry => entry.name !== '小破包'), cursor:r.inventory_state.cursor, count:r.inventory_state.bag.length }; })())")
if [[ $(jq -r '.quantity == 1 and .count == 1 and .cursor == null and (.name == "谪仙露" or .name == "骨片" or .name == "微光珍珠") and (.icon | length > 0)' <<<"$reward") != true ]]; then
  echo "unexpected 小破包 reward: $reward" >&2
  exit 1
fi
wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.stop')"
click_semantic assistant.stop
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"
click_semantic 'assistant.tab.助手统计'
wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '助手统计'"
click_semantic assistant.statistics.refresh
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.statistics.named_uses.some(entry => entry.name === '小破包' && entry.amount === 1)"
reward_index=$(jq -r '.index' <<<"$reward")
pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state.bag.find(entry => entry.index === ${reward_index}); const icon=r.ui_trace.nodes.find(node => node.id === 'inventory.bag.${reward_index}.icon'); return icon?.visible === true && icon.components?.image_asset_state === 'Loaded' && icon.paint?.some(paint => paint.asset_id === item.icon); })()"
pw screenshot --filename "$output_dir/auto-open-after.png" >/dev/null
after=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { bag:r.inventory_state.bag, cursor:r.inventory_state.cursor, running:r.assistant_status_ui.running, action_history:JSON.parse(window.xlqy_action_history(0)), statistics:r.assistant_status_ui.statistics, config:r.assistant_config_ui, reward_icon:r.ui_trace.nodes.find(node => node.id === 'inventory.bag.${reward_index}.icon'), gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")

jq -n --argjson before "$before" --argjson stopped "$stopped" --argjson after "$after" '{
  passed: true,
  scenario: "source assistant AutoOpenItem through ordinary UseItem",
  before: $before,
  stopped_gate: $stopped,
  after: $after
}' > "$output_dir/report.json"

echo "$output_dir/report.json"
