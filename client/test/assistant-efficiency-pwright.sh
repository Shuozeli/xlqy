#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_PLAYER_URL:?set XLQY_PLAYER_URL to an authenticated Web client URL}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-efficiency-pwright/latest}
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
  local edge=${2:-center}
  value "(() => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find(entry => entry.id === '${semantic_id}');
    if (!node?.visible || !node.rect) throw new Error('missing ${semantic_id}');
    const canvas = document.querySelector('#game').getBoundingClientRect();
    const scale = Math.min(canvas.width / 800, canvas.height / 600);
    const logicalX = '${edge}' === 'right'
      ? (node.rect.x + node.rect.width - 800) / 100
      : (node.rect.x + node.rect.width / 2) / 100;
    const logicalY = (node.rect.y + node.rect.height / 2) / 100;
    return [
      Math.round(canvas.left + (canvas.width - 800 * scale) / 2 + logicalX * scale),
      Math.round(canvas.top + (canvas.height - 600 * scale) / 2 + logicalY * scale),
    ];
  })()"
}

click_semantic() {
  local semantic_id=$1
  local edge=${2:-center}
  local coordinates
  coordinates=$(point "$semantic_id" "$edge")
  pw click-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
}

select_interval() {
  local seconds=$1
  local index
  case "$seconds" in
    10) index=0 ;;
    20) index=1 ;;
    30) index=2 ;;
    60) index=3 ;;
    90) index=4 ;;
    120) index=5 ;;
    180) index=6 ;;
    300) index=7 ;;
    *) echo "unsupported source interval: $seconds" >&2; return 1 ;;
  esac
  click_semantic assistant.efficiency.interval.choices right
  wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.efficiency.interval.choice.${index}')"
  click_semantic "assistant.efficiency.interval.choice.${index}"
}

open_protection() {
  if [[ $(value "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')") != true ]]; then
    pw press k >/dev/null
  fi
  wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
  click_semantic 'assistant.tab.保护助手'
  wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '保护助手'"
}

restore_original() {
  local current
  open_protection
  current=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).assistant_config_ui.saved_efficiency)")
  if [[ $(jq -r '.interval_seconds' <<<"$current") != "$original_interval" ]]; then
    select_interval "$original_interval"
  fi
  if [[ $(jq -r '.enabled' <<<"$current") != "$original_enabled" ]]; then
    click_semantic assistant.efficiency.enabled
  fi
  local revision
  revision=$(value "JSON.parse(window.xlqy_render()).assistant_config_ui.server_revision")
  click_semantic assistant.save
  wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision > ${revision} && c.saving === false && c.dirty === false && c.saved_efficiency.enabled === ${original_enabled} && c.saved_efficiency.interval_seconds === ${original_interval}; })()"
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
pw open "$XLQY_PLAYER_URL" >/dev/null
trap 'pw close >/dev/null 2>&1 || true' EXIT

wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && r.frame_rendered === true && r.map?.ready === true && r.player?.sprite_drawn === true && r.actor_sprites?.failed === 0 && r.actor_sprites?.loaded === r.actor_count && r.assistant_status_ui?.synchronized === true && r.assistant_config_ui?.initialized === true && r.assistant_config_ui?.config_version === 13; })()"
open_protection

baseline=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).assistant_config_ui)")
original_enabled=$(jq -r '.saved_efficiency.enabled' <<<"$baseline")
original_interval=$(jq -r '.saved_efficiency.interval_seconds' <<<"$baseline")
target_enabled=$([[ $original_enabled == true ]] && echo false || echo true)
target_label=$([[ $target_enabled == true ]] && echo 开 || echo 关)
target_interval=$([[ $original_interval == 20 ]] && echo 10 || echo 20)
revision=$(jq -r '.server_revision' <<<"$baseline")

select_interval "$target_interval"
click_semantic assistant.efficiency.enabled
wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.dirty === true && c.draft_efficiency.enabled === ${target_enabled} && c.draft_efficiency.interval_seconds === ${target_interval}; })()"
click_semantic assistant.save
wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision > ${revision} && c.saving === false && c.dirty === false && c.saved_efficiency.enabled === ${target_enabled} && c.saved_efficiency.interval_seconds === ${target_interval}; })()"

pw reload >/dev/null
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const c=r.assistant_config_ui; return window.xlqy_ready === true && r.map?.ready === true && r.player?.sprite_drawn === true && c?.initialized === true && c.saved_efficiency.enabled === ${target_enabled} && c.saved_efficiency.interval_seconds === ${target_interval}; })()"
open_protection
wait_for "(() => { const nodes=JSON.parse(window.xlqy_render()).ui_trace.nodes; const text=id=>nodes.find(node=>node.id===id)?.paint?.find(paint=>paint.kind==='text')?.value; return text('assistant.efficiency.enabled') === '${target_label}' && text('assistant.efficiency.interval.choices') === '${target_interval}'; })()"
pw screenshot --filename "$output_dir/assistant-efficiency-reloaded.png" >/dev/null

restore_original
value "JSON.stringify({
  passed: true,
  original: { enabled: ${original_enabled}, interval_seconds: ${original_interval} },
  tested: { enabled: ${target_enabled}, interval_seconds: ${target_interval} },
  final: JSON.parse(window.xlqy_render()).assistant_config_ui.saved_efficiency,
  character: JSON.parse(window.xlqy_render()).hud?.name,
  map: JSON.parse(window.xlqy_render()).map?.name,
  gate: {
    background: JSON.parse(window.xlqy_render()).map?.background,
    textures: JSON.parse(window.xlqy_render()).map?.textures,
    actor_sprites: JSON.parse(window.xlqy_render()).actor_sprites,
    actor_count: JSON.parse(window.xlqy_render()).actor_count,
    player_sprite_drawn: JSON.parse(window.xlqy_render()).player?.sprite_drawn,
  },
})" | jq . > "$output_dir/report.json"

echo "$output_dir/report.json"
