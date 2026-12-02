#!/bin/zsh
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_PLAYER_URL:?set XLQY_PLAYER_URL to the isolated item-icon player URL}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/item-extension-icons-pwright/latest}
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

cleanup() {
  pw close >/dev/null 2>&1 || true
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
pw open "$XLQY_PLAYER_URL" >/dev/null
trap cleanup EXIT INT TERM

# Arrange: fail before checking icons unless the real map, player and actor
# textures have all crossed the same browser-observable readiness gate used by
# the broader Web E2E suite.
wait_for "(() => {
  const r = JSON.parse(window.xlqy_render());
  return window.xlqy_ready === true
    && JSON.parse(window.xlqy_session_state()).screen === 'Game'
    && r.frame_rendered === true
    && r.map?.ready === true
    && r.map.background?.failed === 0
    && r.map.background?.loaded === r.map.background?.expected
    && r.map.textures?.failed === 0
    && r.player?.sprite_drawn === true
    && r.actor_sprites?.failed === 0;
})()"
wait_for "(() => {
  const expected = [
    ['荧光点点', 'item-visual/d7ca3f81fd986e2e'],
    ['鸾凤合鸣', 'item-visual/b1e0ba898935049e'],
    ['雪纷飞', 'item-visual/f36b052cae0aa36a'],
    ['桃舞飘香', 'item-visual/437ea589180f3c50'],
    ['星光灿烂', 'item-visual/03f1901deb10e372'],
    ['心心相印', 'item-visual/bea5c9197519594f'],
    ['龙凤两仪', 'item-visual/ec29f4846f9b0f7e'],
  ];
  const bag = JSON.parse(window.xlqy_render()).inventory_state?.bag ?? [];
  return expected.every(([name, icon], index) => {
    const item = bag.find(entry => entry.index === index);
    return item?.name === name && item.icon === icon && item.quantity === 1;
  });
})()"

# Act: open the actual inventory through its source keyboard interaction.
pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
wait_for "(() => {
  const expected = [
    'item-visual/d7ca3f81fd986e2e',
    'item-visual/b1e0ba898935049e',
    'item-visual/f36b052cae0aa36a',
    'item-visual/437ea589180f3c50',
    'item-visual/03f1901deb10e372',
    'item-visual/bea5c9197519594f',
    'item-visual/ec29f4846f9b0f7e',
  ];
  const r = JSON.parse(window.xlqy_render());
  return expected.every((asset, index) => {
    const node = r.ui_trace.nodes.find(entry => entry.id === 'inventory.bag.' + index + '.icon');
    return node?.visible === true
      && node.components?.image_present === true
      && node.components?.image_asset_state === 'Loaded'
      && decodeURIComponent(node.components?.image_path ?? '').endsWith('/asset/' + asset)
      && node.paint?.some(entry => entry.asset_id === asset);
  });
})()"

# Assert: bind the server-authored item identity to the rendered asset for all
# seven rows, and persist the complete browser-observable state as evidence.
observed=$(value "JSON.stringify((() => {
  const expected = [
    ['荧光点点', 'item-visual/d7ca3f81fd986e2e'],
    ['鸾凤合鸣', 'item-visual/b1e0ba898935049e'],
    ['雪纷飞', 'item-visual/f36b052cae0aa36a'],
    ['桃舞飘香', 'item-visual/437ea589180f3c50'],
    ['星光灿烂', 'item-visual/03f1901deb10e372'],
    ['心心相印', 'item-visual/bea5c9197519594f'],
    ['龙凤两仪', 'item-visual/ec29f4846f9b0f7e'],
  ];
  const r = JSON.parse(window.xlqy_render());
  const rows = expected.map(([name, expected_icon], index) => {
    const item = r.inventory_state.bag.find(entry => entry.index === index);
    const node = r.ui_trace.nodes.find(entry => entry.id === 'inventory.bag.' + index + '.icon');
    const rendered_asset = node?.paint?.find(entry => entry.asset_id)?.asset_id ?? null;
    return {
      index,
      name: item?.name ?? null,
      expected_name: name,
      icon: item?.icon ?? null,
      expected_icon,
      quantity: item?.quantity ?? null,
      image_present: node?.components?.image_present ?? false,
      image_asset_state: node?.components?.image_asset_state ?? null,
      image_path: node?.components?.image_path ?? null,
      rendered_asset,
      passed: item?.name === name
        && item?.icon === expected_icon
        && item?.quantity === 1
        && node?.visible === true
        && node.components?.image_present === true
        && node.components?.image_asset_state === 'Loaded'
        && decodeURIComponent(node.components?.image_path ?? '').endsWith('/asset/' + expected_icon)
        && rendered_asset === expected_icon,
    };
  });
  return {
    gate: {
      frame_rendered: r.frame_rendered,
      map_ready: r.map?.ready,
      background: r.map?.background,
      textures: r.map?.textures,
      player_sprite_drawn: r.player?.sprite_drawn,
      actor_sprites: r.actor_sprites,
    },
    rows,
    passed: rows.every(row => row.passed),
  };
})())")

if ! jq -e '.passed and (.rows | length == 7) and all(.rows[]; .passed)' <<<"$observed" >/dev/null; then
  jq . <<<"$observed" >&2
  exit 1
fi

pw screenshot --filename "$output_dir/item-extension-icons.png" >/dev/null
jq -n \
  --arg generated_at "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg url "$XLQY_PLAYER_URL" \
  --arg screenshot "item-extension-icons.png" \
  --argjson observed "$observed" \
  '{schema_version:1,generated_at:$generated_at,url:$url,screenshot:$screenshot,passed:$observed.passed,gate:$observed.gate,rows:$observed.rows}' \
  > "$output_dir/report.json"
jq '{passed,gate,rows:[.rows[]|{index,name,icon,image_asset_state,rendered_asset,passed}]}' "$output_dir/report.json"
