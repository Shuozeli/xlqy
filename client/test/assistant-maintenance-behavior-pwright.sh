#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_PLAYER_URL:?set XLQY_PLAYER_URL to the isolated maintenance player URL}"
: "${XLQY_SIMULATION_URL:?set XLQY_SIMULATION_URL to the debug simulation HTTP origin}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-maintenance-behavior-pwright/latest}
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
  pw click-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
}

hover_semantic() {
  local coordinates
  coordinates=$(point "$1")
  pw hover-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
}

server_clock() {
  local command=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-${command//\//-}.txt" -w '%{http_code}' \
    -X POST "${XLQY_SIMULATION_URL}/debug/simulation/${command}")
  [[ $status == 204 ]]
}

advance_callbacks() {
  local count=$1
  local index
  for ((index = 0; index < count; index += 1)); do
    server_clock advance/1000
    # Each logical second must be observed before advancing again: the source
    # callback deliberately counts late delivery once rather than catching up.
    sleep 0.05
  done
}

tooltip_lines() {
  value "JSON.stringify(JSON.parse(window.xlqy_render()).ui_trace.nodes
    .filter(node => node.id.startsWith('inventory.tooltip.line.'))
    .sort((left, right) => (left.rect?.y ?? 0) - (right.rect?.y ?? 0))
    .map(node => node.components?.text_value ?? ''))"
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

# Arrange: the server clock was paused before login, so the source callback
# lifetime starts at zero. Require a complete playable frame and the exact
# damaged/unidentified source item before editing the assistant configuration.
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && r.frame_rendered === true && r.map?.ready === true && r.map.background?.failed === 0 && r.map.textures?.failed === 0 && r.player?.sprite_drawn === true && r.actor_sprites?.failed === 0 && r.assistant_status_ui?.synchronized === true && r.assistant_config_ui?.initialized === true && r.assistant_config_ui?.config_version === 13; })()"
wait_for "(() => { const item=JSON.parse(window.xlqy_render()).inventory_state?.bag?.find(item => item.index === 7); return item?.name === '金鳞刀' && item.quantity === 1; })()"
pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
wait_for "(() => { const icon=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(node => node.id === 'inventory.bag.7.icon'); return icon?.visible === true && icon.components?.image_asset_state === 'Loaded'; })()"
hover_semantic inventory.bag.7
wait_for "(() => JSON.parse(window.xlqy_render()).ui_trace.nodes.some(node => node.id.startsWith('inventory.tooltip.line.') && node.components?.text_value === '物品未鉴定'))()"
before_lines=$(tooltip_lines)
before=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { gold:r.character_state.gold, running:r.assistant_status_ui.running, action_history:JSON.parse(window.xlqy_action_history(0)), gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")
pw screenshot --filename "$output_dir/maintenance-before.png" >/dev/null
pw press e >/dev/null
wait_for "!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"

# Act: turn on both original basic-page checkboxes and save, but deliberately
# never start the assistant. Source maintenance runs before the Running gate.
pw press k >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
config=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).assistant_config_ui)")
revision=$(jq -r '.server_revision' <<<"$config")
config_changed=false
if [[ $(jq -r '.saved_auto_repair' <<<"$config") != true ]]; then
  click_semantic assistant.auto-repair.master
  config_changed=true
fi
if [[ $(jq -r '.saved_auto_identify' <<<"$config") != true ]]; then
  click_semantic assistant.auto-identify.master
  config_changed=true
fi
if [[ $config_changed == true ]]; then
  wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.draft_auto_repair === true && c.draft_auto_identify === true && c.dirty === true; })()"
  click_semantic assistant.save
  wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision > ${revision} && c.saving === false && c.dirty === false && c.saved_auto_repair === true && c.saved_auto_identify === true; })()"
else
  wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision === ${revision} && c.saving === false && c.dirty === false && c.draft_auto_repair === true && c.draft_auto_identify === true && c.saved_auto_repair === true && c.saved_auto_identify === true; })()"
fi
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"

# The first second establishes the source callback epoch. After 599 logical
# seconds only counters 1..598 have fired, so neither service may run early.
advance_callbacks 599
early=$(value "JSON.stringify(JSON.parse(window.xlqy_action_history(0)))")
if jq -e '.events | any(.kind == "repair" or .kind == "identify")' <<<"$early" >/dev/null; then
  echo 'maintenance fired before source callback 600' >&2
  exit 1
fi

# Two more seconds admit counters 599 and 600. The ordinary item-service path
# must publish repair first, then identify, while the assistant stays stopped.
advance_callbacks 2
wait_for "(() => { const events=JSON.parse(window.xlqy_action_history(0)).events.filter(event => event.kind === 'repair' || event.kind === 'identify'); return events.length === 2 && events[0].kind === 'repair' && events[0].result === 'accepted' && events[0].quantity === 1 && events[1].kind === 'identify' && events[1].result === 'accepted' && events[1].quantity === 1; })()"
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"

# Assert through the visible inventory: identification removes the warning and
# repair exposes a full-durability line. The authoritative gold balance must
# decrease, and all renderer preconditions remain healthy.
if [[ $(value "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')") == true ]]; then
  click_semantic assistant.close
fi
wait_for "!JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
hover_semantic inventory.bag.7
wait_for "(() => { const lines=JSON.parse(window.xlqy_render()).ui_trace.nodes.filter(node => node.id.startsWith('inventory.tooltip.line.')).map(node => node.components?.text_value ?? ''); const durability=lines.find(line => line.startsWith('耐久度 ')); if (!durability) return false; const match=durability.match(/^耐久度 (\d+)\/(\d+)$/); return match && match[1] === match[2] && !lines.includes('物品未鉴定'); })()"
after_lines=$(tooltip_lines)
pw screenshot --filename "$output_dir/maintenance-after.png" >/dev/null
after=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { gold:r.character_state.gold, running:r.assistant_status_ui.running, action_history:JSON.parse(window.xlqy_action_history(0)), config:r.assistant_config_ui, gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")

jq -n \
  --argjson before "$before" \
  --argjson early "$early" \
  --argjson after "$after" \
  --argjson before_lines "$before_lines" \
  --argjson after_lines "$after_lines" '
  if $after.gold >= $before.gold then error("maintenance did not charge source gold") else
  {
    passed: true,
    scenario: "source stopped-assistant maintenance callback 600",
    before: ($before + {tooltip_lines: $before_lines}),
    before_callback_600: $early,
    after: ($after + {tooltip_lines: $after_lines})
  }
  end
' > "$output_dir/report.json"

echo "$output_dir/report.json"
