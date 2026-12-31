#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_GAME_URL:?set XLQY_GAME_URL to the isolated auto-open matrix route}"
: "${XLQY_SIMULATION_URL:?set XLQY_SIMULATION_URL to the debug simulation HTTP origin}"
: "${XLQY_ASSET_BASE:?set XLQY_ASSET_BASE to the isolated server asset origin}"
: "${XLQY_SERVER_PORT:?set XLQY_SERVER_PORT to the isolated server port}"
: "${XLQY_ACCOUNT:?set XLQY_ACCOUNT to the seeded matrix account}"
: "${XLQY_PASSWORD:?set XLQY_PASSWORD to the seeded matrix password}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-auto-open-matrix-pwright/latest}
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
  local coordinates
  coordinates=$(point "$1")
  pw hover-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
  pw click-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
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

player_url() {
  local character=$1
  # A release web build bakes its production ws-url into index.html, which
  # wins over server-port: name the isolated server explicitly.
  printf '%s?account=%s&password=%s&char=%s&server-port=%s&asset-base=%s&ws-url=%s&server-http-base=%s&debug-simulation=1' \
    "$XLQY_GAME_URL" \
    "$(jq -rn --arg value "$XLQY_ACCOUNT" '$value|@uri')" \
    "$(jq -rn --arg value "$XLQY_PASSWORD" '$value|@uri')" \
    "$(jq -rn --arg value "$character" '$value|@uri')" \
    "$XLQY_SERVER_PORT" \
    "$(jq -rn --arg value "$XLQY_ASSET_BASE" '$value|@uri')" \
    "$(jq -rn --arg value "${XLQY_SIMULATION_URL/http:/ws:}/ws" '$value|@uri')" \
    "$(jq -rn --arg value "$XLQY_SIMULATION_URL" '$value|@uri')"
}

open_player() {
  local character=$1
  pw close >/dev/null 2>&1 || true
  pw open "$(player_url "$character")" >/dev/null
  wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && r.frame_rendered === true && r.hud?.name === '${character}' && r.map?.ready === true && r.map.background?.failed === 0 && r.map.background?.loaded === r.map.background?.expected && r.map.textures?.failed === 0 && r.player?.sprite_drawn === true && r.actor_sprites?.failed === 0 && r.actor_sprites?.loaded === r.actor_count && r.assistant_status_ui?.synchronized === true && r.assistant_config_ui?.initialized === true && r.assistant_config_ui?.config_version === 13; })()"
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

save_auto_open() {
  open_assistant
  local config revision
  config=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).assistant_config_ui)")
  revision=$(jq -r '.server_revision' <<<"$config")
  if [[ $(jq -r '.saved_auto_open_package' <<<"$config") != true ]]; then
    click_semantic assistant.auto-open-package.master
    wait_for "JSON.parse(window.xlqy_render()).assistant_config_ui.draft_auto_open_package === true"
    click_semantic assistant.save
    wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision > ${revision} && c.saving === false && c.dirty === false && c.saved_auto_open_package === true; })()"
  fi
  wait_for "JSON.parse(window.xlqy_render()).assistant_config_ui.saved_auto_open_package === true"
}

stop_and_refresh_statistics() {
  open_assistant
  wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.stop')"
  click_semantic assistant.stop
  wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"
  click_semantic 'assistant.tab.助手统计'
  wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '助手统计'"
  click_semantic assistant.statistics.refresh
}

verify_source_icon() {
  local package=$1
  pw press e >/dev/null
  wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
  local index
  index=$(value "JSON.parse(window.xlqy_render()).inventory_state.bag.find(entry => entry.name === '${package}').index")
  wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state.bag.find(entry => entry.index === ${index}); const icon=r.ui_trace.nodes.find(node => node.id === 'inventory.bag.${index}.icon'); return item?.name === '${package}' && Boolean(item.icon) && icon?.visible === true && icon.components?.image_asset_state === 'Loaded' && icon.paint?.some(paint => paint.asset_id === item.icon); })()"
  pw press e >/dev/null
  wait_for "!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
}

results='[]'

run_allowed() {
  local character=$1
  local package=$2
  local occupied=$3
  local slug=$4

  open_player "$character"
  wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return r.inventory_state.bag.length === ${occupied} && r.inventory_state.bag.some(entry => entry.name === '${package}') && r.inventory_state.cursor === null && r.assistant_status_ui.running === false; })()"
  verify_source_icon "$package"
  local before stopped after reward_name result
  before=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { occupied:r.inventory_state.bag.length, source:r.inventory_state.bag.find(entry => entry.name === '${package}'), cursor:r.inventory_state.cursor, action_history:JSON.parse(window.xlqy_action_history(0)), gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")

  # Bag indices before opening: a reward is the one new bag entry, or the
  # cursor item when the bag is full (0e0079a07: AddSpcItem -> m_PickItem).
  # It can also take the package's freed index or stack onto an existing
  # entry, so find the one entry that is new or grew since before opening.
  local before_bag reward_js
  before_bag=$(value "JSON.stringify(Object.fromEntries(JSON.parse(window.xlqy_render()).inventory_state.bag.map(entry => [entry.index, [entry.name, entry.quantity]])))")
  reward_js="(r.inventory_state.cursor ? { ...r.inventory_state.cursor, delta:r.inventory_state.cursor.quantity } : (() => { const b=${before_bag}; const e=r.inventory_state.bag.find(entry => entry.name !== '${package}' && (!b[entry.index] || b[entry.index][0] !== entry.name || entry.quantity > b[entry.index][1])); return e && { ...e, delta:(b[e.index] && b[e.index][0] === e.name) ? e.quantity - b[e.index][1] : e.quantity }; })())"
  save_auto_open
  wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"
  advance_second
  advance_second
  stopped=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { occupied:r.inventory_state.bag.length, source:r.inventory_state.bag.find(entry => entry.name === '${package}'), cursor:r.inventory_state.cursor, action_history:JSON.parse(window.xlqy_action_history(0)) }; })())")
  if [[ $(jq -r --arg package "$package" --argjson occupied "$occupied" '.occupied == $occupied and .source.name == $package and .cursor == null and ([.action_history.events[] | select(.kind == "item_use")] | length == 0)' <<<"$stopped") != true ]]; then
    echo "${character}: package changed while assistant stopped" >&2
    return 1
  fi

  open_assistant
  wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.start')"
  click_semantic assistant.start
  wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === true"
  local opened=false
  for _ in {1..5}; do
    advance_second
    if [[ $(value "(() => { const r=JSON.parse(window.xlqy_render()); return Boolean(${reward_js}?.name) && JSON.parse(window.xlqy_action_history(0)).events.some(event => event.kind === 'item_use' && event.result === 'accepted' && event.item_name === '${package}' && event.quantity === 1); })()") == true ]]; then
      opened=true
      break
    fi
  done
  [[ $opened == true ]]
  reward_name=$(value "(() => { const r=JSON.parse(window.xlqy_render()); return ${reward_js}.name; })()")
  local on_cursor reward_index
  on_cursor=$(value "JSON.parse(window.xlqy_render()).inventory_state.cursor !== null")
  reward_index=$(value "(() => { const r=JSON.parse(window.xlqy_render()); return ${reward_js}.index ?? -1; })()")
  wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const reward=${reward_js}; return [$((occupied - 1)), ${occupied}].includes(r.inventory_state.bag.length) && !r.inventory_state.bag.some(entry => entry.name === '${package}') && reward?.delta === 1 && reward.name !== '${package}' && Boolean(reward.icon); })()"

  stop_and_refresh_statistics
  wait_for "(() => { const s=JSON.parse(window.xlqy_render()).assistant_status_ui.statistics; return s.named_uses.some(entry => entry.name === '${package}' && entry.amount === 1) && s.named_items.some(entry => entry.name === '${reward_name}' && entry.amount === 1); })()"
  if [[ $on_cursor == true ]]; then
    pw hover-at 400 300 >/dev/null
    wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const cursor=r.ui_trace.nodes.find(node => node.id === 'cursor.carried-item'); return cursor?.visible === true && cursor.components?.image_asset_state === 'Loaded' && cursor.paint?.some(paint => paint.asset_id === r.inventory_state.cursor.icon); })()"
  fi
  # The 3.0 bag has its pager at the lower left, below the assistant window.
  click_semantic assistant.title.close
  wait_for "!JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
  pw press e >/dev/null
  wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
  if [[ $on_cursor != true ]]; then
    # The bag window shows 40 slots per page; page to the reward's slot.
    local page
    for ((page = 0; page < reward_index / 40; page++)); do
      click_semantic inventory.next
    done
    wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state.bag.find(entry => entry.index === ${reward_index}); const icon=r.ui_trace.nodes.find(node => node.id === 'inventory.bag.${reward_index}.icon'); return icon?.visible === true && icon.components?.image_asset_state === 'Loaded' && icon.paint?.some(paint => paint.asset_id === item.icon); })()"
  fi
  pw screenshot --filename "$output_dir/${slug}.png" >/dev/null
  after=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { occupied:r.inventory_state.bag.length, remaining_packages:r.inventory_state.bag.filter(entry => entry.name.endsWith('包')).map(entry => entry.name), cursor:r.inventory_state.cursor, running:r.assistant_status_ui.running, action_history:JSON.parse(window.xlqy_action_history(0)), statistics:r.assistant_status_ui.statistics, cursor_icon:r.ui_trace.nodes.find(node => node.id === 'cursor.carried-item'), gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")
  result=$(jq -n --arg character "$character" --arg package "$package" --arg slug "$slug" --argjson before "$before" --argjson stopped "$stopped" --argjson after "$after" '{character:$character, package:$package, screenshot:($slug + ".png"), expected:"opened", before:$before, stopped_gate:$stopped, after:$after}')
  results=$(jq -c --argjson result "$result" '. + [$result]' <<<"$results")
  echo "passed ${character}: ${package} -> ${reward_name}"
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
trap cleanup EXIT

characters=(小破包测 大破包测 小布包测 大布包测 小麻包测 大麻包测 初药包测 二药包测 三药包测 四药包测 五药包测)
packages=(小破包 大破包 小布包 大布包 小麻包 大麻包 初级药包 二级药包 三级药包 四级药包 五级药包)
slugs=(small-broken large-broken small-cloth large-cloth small-hemp large-hemp medicine-basic medicine-two medicine-three medicine-four medicine-five)

for index in "${!characters[@]}"; do
  run_allowed "${characters[$index]}" "${packages[$index]}" 1 "${slugs[$index]}"
done
run_allowed 优先包测 小破包 11 priority
run_allowed 四十格测 小破包 40 occupied-40
# Since 3e3eab913 the source `> 40` gate (Assistant.cpp:999, the whole original
# bag, Equip.cpp:154) is compared with the remake's 200-slot bag, so 41
# occupied entries still open.
run_allowed 四一格测 小破包 41 occupied-41

jq -n --argjson results "$results" '{
  passed: true,
  scenario: "source AutoOpenItem 11-package priority and 40/41 occupancy (200-slot bag) matrix",
  case_count: ($results | length),
  opened_count: ($results | map(select(.expected == "opened")) | length),
  results: $results
}' > "$output_dir/report.json"

echo "$output_dir/report.json"
