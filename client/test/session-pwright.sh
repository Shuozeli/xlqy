#!/bin/zsh
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

if (( $# < 2 )); then
  print -u2 "usage: $0 <game-url> <output-directory>"
  exit 2
fi

game_url=$1
output_dir=${2:A}
script_dir=${0:A:h}
workspace_root=${script_dir:h:h:h}
hover_oracle="$script_dir/fixtures/newcomer-taoist-female-item-hover.json"
icon_manifest="$workspace_root/xlqy-game/tools/item-icon-mapping.json"
icon_source_lock="$workspace_root/xlqy-game/tools/item-icon-source-lock.json"
icon_checker="$workspace_root/xlqy-game/tools/check_item_icon_mapping.py"
icon_http_checker="$workspace_root/xlqy-game/tools/check_item_icon_http.py"
icon_catalogue="$workspace_root/xlqy3/data/items/catalogue.json"
asset_registry="$workspace_root/xlqy-game/assets/asset-registry.json"
mkdir -p "$output_dir"
run_id="$(date +%s)-$$-$RANDOM"
compact_id=${run_id//-/}
account="e2e${compact_id}"
character="c${compact_id[-12,-1]}"
password=playpass
wrong_password="anything"
browser_dir="$output_dir/pwright-state-$run_id"
mkdir -p "$browser_dir"
cd "$browser_dir"

# Fail before opening Chrome when any of the 1,145 resolved inventory icons no
# longer matches its catalogue id, immutable source pixels, manifest, or asset
# registry entry. The catalogue is a required checkout: falling back to HEAD
# would accidentally validate stale data instead of the worktree under test.
icon_audit_report="$output_dir/item-icon-mapping-audit.json"
if [[ ! -f "$icon_catalogue" ]]; then
  print -u2 "required worktree catalogue is not checked out: $icon_catalogue"
  exit 1
fi
if ! uv run --with pillow==12.3.0 python "$icon_checker" \
  --catalogue "$icon_catalogue" \
  --source-lock "$icon_source_lock" \
  --manifest "$icon_manifest" \
  --registry "$asset_registry" \
  --assets "$workspace_root/xlqy-game/assets/items" \
  --report "$icon_audit_report" >/dev/null; then
  jq '{passed, failure_counts}' "$icon_audit_report" >&2
  exit 1
fi

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status
pw=(pwright --cdp "$xlqy_cdp_url")
tab_open=0

cleanup() {
  if (( tab_open )); then
    "${pw[@]}" close >/dev/null 2>&1 || true
    tab_open=0
  fi
}
trap cleanup EXIT INT TERM

open_game() {
  "${pw[@]}" open "$1"
  tab_open=1
}

close_game() {
  cleanup
}

semantic_position() {
  local semantic_id=$1
  "${pw[@]}" eval "(() => { const r=JSON.parse(window.xlqy_render()); const n=(r.ui_trace?.nodes??[]).find(v=>v.id==='${semantic_id}'); if(!n?.rect) throw new Error('missing ${semantic_id}'); const c=[(n.rect.x+n.rect.width/2)/100,(n.rect.y+n.rect.height/2)/100]; const canvas=document.querySelector('#game').getBoundingClientRect(); const s=Math.min(canvas.width/800,canvas.height/600); return [Math.round(canvas.left+(canvas.width-800*s)/2+c[0]*s),Math.round(canvas.top+(canvas.height-600*s)/2+c[1]*s)]; })()"
}

click_semantic() {
  local x y
  read -r x y <<<"$(semantic_position "$1" | jq -r '@tsv')"
  "${pw[@]}" click-at "$x" "$y"
}

hover_semantic() {
  local x y
  read -r x y <<<"$(semantic_position "$1" | jq -r '@tsv')"
  "${pw[@]}" hover-at "$x" "$y"
}

source_position() {
  local source_x=$1
  local source_y=$2
  "${pw[@]}" eval "(() => { const canvas=document.querySelector('#game').getBoundingClientRect(); const s=Math.min(canvas.width/800,canvas.height/600); return [Math.round(canvas.left+(canvas.width-800*s)/2+${source_x}*s),Math.round(canvas.top+(canvas.height-600*s)/2+${source_y}*s)]; })()"
}

click_source() {
  local x y
  read -r x y <<<"$(source_position "$1" "$2" | jq -r '@tsv')"
  "${pw[@]}" click-at "$x" "$y"
}

start_movement_probe() {
  "${pw[@]}" eval '(() => {
    const probe = {
      started: false,
      ended: false,
      moving_frames: 0,
      invisible_frames: 0,
      running_animation_frames: 0,
      samples: [],
    };
    window.__xlqy_movement_probe = probe;
    // Generated player frames are keyed .../<variant>/<"1" + UTF-8 hex of the
    // action>/<direction>/<frame>/<cloth>/<weapon>.png; 跑步 is 1e8b791e6ada5.
    const running = "/1" + Array.from(new TextEncoder().encode("跑步"))
      .map((byte) => byte.toString(16).padStart(2, "0")).join("") + "/";
    const sample = () => {
      const player = JSON.parse(window.xlqy_render()).player;
      if (player.moving) {
        probe.started = true;
        probe.moving_frames += 1;
        if (!player.sprite_drawn) probe.invisible_frames += 1;
        if (player.sprite_drawn && player.action === "跑步" && String(player.frame_url ?? "").includes(running)) {
          probe.running_animation_frames += 1;
        }
        if (probe.samples.length < 16) {
          probe.samples.push({
            action: player.action,
            frame_url: player.frame_url,
            predicted: player.predicted,
            sprite_drawn: player.sprite_drawn,
          });
        }
      } else if (probe.started) {
        probe.ended = true;
        return;
      }
      requestAnimationFrame(sample);
    };
    requestAnimationFrame(sample);
    return true;
  })()' >/dev/null
}

save_movement_probe() {
  "${pw[@]}" eval 'window.__xlqy_movement_probe' | jq . > "$1"
}

movement_probe_passed() {
  jq -e '
    .started == true and
    .ended == true and
    .moving_frames > 0 and
    .invisible_frames == 0 and
    .running_animation_frames > 0
  ' "$1" >/dev/null
}

type_canvas() {
  local value=$1
  local index
  for ((index = 1; index <= ${#value}; index++)); do
    "${pw[@]}" press "${value[index]}"
  done
}

wait_screen() {
  "${pw[@]}" wait-until "window.xlqy_ready===true && JSON.parse(window.xlqy_session_state()).screen==='$1'" --timeout 120000
}

wait_image() {
  "${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='$1' && n.components?.image_asset_state==='Loaded')" --timeout 30000
}

wait_character_create_images() {
  "${pw[@]}" wait-until "(() => { const required=['session.character-create.background','session.character-create.cloud-1','session.character-create.cloud-2','session.character-create.hero','session.character-create.panel','session.character-create.name-frame','session.character-create.archetype.warrior-male','session.character-create.archetype.warrior-female','session.character-create.archetype.mage-male','session.character-create.archetype.mage-female','session.character-create.archetype.taoist-male','session.character-create.archetype.taoist-female']; const nodes=JSON.parse(window.xlqy_render()).ui_trace.nodes; return required.every(id=>nodes.some(n=>n.id===id && n.components?.image_asset_state==='Loaded')); })()" --timeout 120000
}

wait_action_frame() {
  local archetype=$1
  "${pw[@]}" wait-until "(() => { const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==='session.character-create.hero'); return new RegExp('${archetype}_action_f(?!000)[0-9]{3}\\\\.png$').test(n?.components?.image_path??'') && n?.components?.image_asset_state==='Loaded'; })()" --timeout 120000
}

# Arrange: open the production WASM without startup credentials, on the source login screen.
open_game "$game_url"
# Forget any remembered login (8de01aa43 记住登录状态) left in the shared
# Chrome profile, so the page shows the typed-login screen.
"${pw[@]}" wait-until "window.xlqy_ready===true" --timeout 120000 >/dev/null
"${pw[@]}" eval "(()=>{const k=['xlqy.remembered-login','xlqy.remembered-account'];const p=k.filter(x=>localStorage.getItem(x)!==null);k.forEach(x=>localStorage.removeItem(x));if(p.length){window.__xlqy_forgot_login=true;location.reload();}return p.length;})()" >/dev/null
"${pw[@]}" wait-until "!window.__xlqy_forgot_login && window.xlqy_ready===true" --timeout 120000 >/dev/null
wait_screen Login
wait_image session.login.background
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.login.background' && n.components?.image_path?.endsWith('/assets/ui/session/login-background-generated.png'))" --timeout 30000
"${pw[@]}" screenshot --filename "$output_dir/00-login.png"
click_semantic session.login.clear

# Act: use real canvas pointer and key events to register a previously unseen account.
click_semantic session.login.account
type_canvas "$account"
click_semantic session.login.password
type_canvas "$password"
click_semantic session.login.tab.register
for field in account:"$account" qq:1008611 password:"$password" password2:"$password"; do
  "${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.login.reg.'+'${field%%:*}'&&n.rect)" --timeout 10000
  click_semantic "session.login.reg.${field%%:*}"
  type_canvas "${field#*:}"
done
click_semantic session.login.reg.submit
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.login.submit'&&n.rect)" --timeout 10000
click_semantic session.login.submit

# Assert: registration reaches the independent character selection screen.
wait_screen CharacterSelect
"${pw[@]}" wait-until "JSON.parse(window.xlqy_session_state()).characters.length===0" --timeout 30000
wait_image session.character-select.background
"${pw[@]}" screenshot --filename "$output_dir/01-empty-character-select.png"

# Arrange: open source-compatible character creation and exercise all six archetypes.
click_semantic session.character-select.create
wait_screen CharacterCreate
wait_image session.character-create.background
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.character-create.background' && n.components?.image_path?.endsWith('/assets/ui/character-creation/background-generated-v3.png'))" --timeout 30000
wait_character_create_images
for archetype in warrior-male warrior-female mage-male mage-female taoist-male taoist-female; do
  click_semantic "session.character-create.choice.${archetype}"
  "${pw[@]}" wait-until "JSON.parse(window.xlqy_session_state()).archetype==='${archetype}'" --timeout 10000
  wait_action_frame "$archetype"
done
# The WASM resolves static UI assets through `asset-base`, which is allowed to
# differ from the page origin. Probe the same configured boundary instead of
# accidentally requiring every thin WASM shell to duplicate the audio files.
"${pw[@]}" eval "(async () => { const params=new URLSearchParams(location.search); const configured=params.get('asset-base') || document.querySelector('meta[name=\"xlqy-asset-base\"]')?.content || location.origin; const base=configured.endsWith('/') ? configured.slice(0,-1) : configured; const names=['000','001','002','003','004','005']; for (const name of names) { const response=await fetch(base+'/assets/ui/character-creation/sound/voice-'+name+'.wav'); if (!response.ok) throw new Error('voice '+name+' HTTP '+response.status); const bytes=new Uint8Array(await response.arrayBuffer()); const text=(start,end)=>String.fromCharCode(...bytes.slice(start,end)); if (text(0,4)!=='RIFF' || text(8,12)!=='WAVE') throw new Error('voice '+name+' is not WAVE'); } return true; })()"
"${pw[@]}" screenshot --filename "$output_dir/02-character-create-action.png"

# Act: name and create the character through real canvas input.
click_semantic session.character-create.name
type_canvas "$character"
"${pw[@]}" wait-until "(() => { const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==='session.character-create.hero'); return /taoist-female_standing_f[0-9]{3}\\.png$/.test(n?.components?.image_path??'') && n?.components?.image_asset_state==='Loaded'; })()" --timeout 30000
"${pw[@]}" screenshot --filename "$output_dir/02-character-create.png"
click_semantic session.character-create.confirm

# Assert: the real server creates the source profession/gender and enters the world.
wait_screen Game
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).frame_rendered===true && JSON.parse(window.xlqy_render()).player.sprite_drawn===true" --timeout 120000
"${pw[@]}" screenshot --filename "$output_dir/03-first-entry.png"

# Assert: a new character is the original level-1 白名 (docs/new-character-
# starter-pack.md): no money, nothing equipped, every F1-F10 quick-bar slot
# filled, and exactly the two kept newcomer-script items (尺素仙笺 and
# 新手大礼包) in the bag. Every occupied slot must paint the exact item icon;
# a populated model without a decoded image is a broken game screen.
starter_policy=$(jq -c '.starter_policy' "$hover_oracle")
"${pw[@]}" press e
"${pw[@]}" wait-until "(() => { const r=JSON.parse(window.xlqy_render()); return r.window?.open?.includes('Inventory') && r.window?.inventory?.bag?.some(cell=>cell.item); })()" --timeout 30000
inventory_icons_ok=1
starter_layout_ok=1
expected_bag_count=$(jq '.bag | length' <<<"$starter_policy")
if ! "${pw[@]}" wait-until "(() => { const r=JSON.parse(window.xlqy_render()); const bag=r.window.inventory.bag.filter(cell=>cell.item); const loaded=(cell)=>{ const node=r.ui_trace.nodes.find(node=>node.id==='inventory.bag.'+cell.index+'.icon'); return node?.components?.image_present===true && node.components.image_asset_state==='Loaded'; }; return bag.length===${expected_bag_count} && r.window.inventory.equip.every(item=>!item) && bag.every(loaded); })()" --timeout 10000; then
  inventory_icons_ok=0
fi
inventory_snapshot() {
  "${pw[@]}" eval '(() => { const r=JSON.parse(window.xlqy_render()); const inspect=(cells)=>cells.map(cell=>{ const node=r.ui_trace.nodes.find(node=>node.id==="inventory.bag."+cell.index+".icon"); return {index:cell.index,name:cell.item.name,icon:cell.item.icon,quantity:cell.item.quantity??null,enchant:cell.item.enchant??null,image_present:node?.components?.image_present??false,image_asset_state:node?.components?.image_asset_state??null,image_path:node?.components?.image_path ? decodeURIComponent(node.components.image_path) : null}; }); return {level:r.hud?.level??null,gold:r.window.inventory.gold,hud_gold:r.hud?.gold??null,quick_skill_ids:r.hud?.quick_skill_ids??null,bag:inspect(r.window.inventory.bag.filter(cell=>cell.item)),equip:r.window.inventory.equip.map((item,index)=>({index,item})).filter(cell=>cell.item).map(cell=>({index:cell.index,name:cell.item.name}))}; })()' \
    | jq --slurpfile registry "$asset_registry" \
      '.bag |= map(($registry[0].entries[.icon] // null) as $path | .matches_asset = (.image_path != null and $path != null and (.image_path | endswith("/assets/" + $path))))'
}
starter_layout=$(inventory_snapshot)
jq . <<<"$starter_layout" > "$output_dir/03a-inventory-icons.json"
if ! jq -e --argjson expected "$starter_policy" '
  .level == $expected.level and
  .gold == $expected.gold and
  .hud_gold == $expected.gold and
  (.equip | length) == 0 and
  (.quick_skill_ids | length) == $expected.quick_bar_slots and
  all(.quick_skill_ids[]; . != null and . != "" and . != 0) and
  ([.bag[] | {index,name,icon}] == [$expected.bag[] | {index,name,icon}]) and
  all(.bag[]; .image_present and .image_asset_state == "Loaded" and .matches_asset)
' <<<"$starter_layout" >/dev/null; then
  starter_layout_ok=0
fi
"${pw[@]}" screenshot --filename "$output_dir/03a-inventory-icons.png"

# Hover one bag cell and compare its icon, BIG provenance and complete tooltip
# against an oracle entry. Wu Xing is the one live per-item roll, so it may be
# absent (roll 0) or exactly one of the five source elements. Sets
# hover_item_passed and writes "$hover_output_dir/<result_name>.json".
hover_item_passed=0
hover_bag_item() {
  local index=$1 oracle_item=$2 result_name=$3
  local expected_name expected_icon expected_source_image expected_virtual_path
  local mapping_entry mapping_icon_sha expected_registry_path asset_id recovered_asset_rel recovered_asset_file
  local recovered_file_sha recovered_file_size tooltip_ready observed asset_url actual_icon_sha digest result
  expected_name=$(jq -r '.name' <<<"$oracle_item")
  expected_icon=$(jq -r '.icon' <<<"$oracle_item")
  expected_source_image=$(jq -r '.source_image' <<<"$oracle_item")
  expected_virtual_path=$(jq -rn --arg source "$expected_source_image" \
    '$source | gsub("\\\\"; "/") | ascii_downcase | . + "_2.img"')
  mapping_entry=$(jq -c --arg icon "$expected_icon" \
    'first(.entries[] | select(.id == $icon)) // {}' "$icon_manifest")
  mapping_icon_sha=$(jq -r '.png_sha256 // empty' <<<"$mapping_entry")
  expected_registry_path=$(jq -r --arg icon "$expected_icon" '.entries[$icon] // "missing-registry-entry"' "$asset_registry")
  asset_id=${expected_icon#item-visual/}
  recovered_asset_rel="xlqy-game/assets/items/$asset_id.png"
  recovered_asset_file="$workspace_root/$recovered_asset_rel"
  recovered_file_sha=$(shasum -a 256 "$recovered_asset_file" | awk '{print $1}')
  recovered_file_size=$(stat -f '%z' "$recovered_asset_file")

  hover_semantic "inventory.bag.$index" >/dev/null
  tooltip_ready=1
  if ! "${pw[@]}" wait-until "(() => { const r=JSON.parse(window.xlqy_render()); const lines=r.ui_trace.nodes.filter(node=>node.id.startsWith('inventory.tooltip.line.')).map(node=>node.components?.text_value); return r.ui_trace.nodes.some(node=>node.id==='inventory.tooltip') && lines.some(line=>line?.includes('${expected_name}')); })()" --timeout 10000 >/dev/null; then
    tooltip_ready=0
  fi
  observed=$("${pw[@]}" eval "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.window.inventory.bag.find(cell=>cell.index===${index})?.item; const icon=r.ui_trace.nodes.find(node=>node.id==='inventory.bag.${index}.icon'); const lines=r.ui_trace.nodes.filter(node=>node.id.startsWith('inventory.tooltip.line.')).sort((left,right)=>(left.rect?.y??0)-(right.rect?.y??0)).map(node=>({text:node.components?.text_value??'',color:node.paint?.find(paint=>paint.kind==='text')?.color??null,rect:node.rect??null})); return {item:item??null,icon:{image_present:icon?.components?.image_present??false,image_asset_state:icon?.components?.image_asset_state??null,image_path:icon?.components?.image_path??null,matches_asset:icon?.components?.image_path ? decodeURIComponent(icon.components.image_path).endsWith('/assets/${expected_registry_path}') : false},lines}; })()")
  asset_url=$(jq -r '.icon.image_path // empty' <<<"$observed")
  actual_icon_sha=""
  if [[ -n "$asset_url" ]]; then
    if digest=$(curl -fsS --max-time 30 "$asset_url" | shasum -a 256 | awk '{print $1}'); then
      actual_icon_sha=$digest
      last_asset_url=$asset_url
    fi
  fi
  "${pw[@]}" screenshot --filename "$hover_output_dir/$result_name.png" >/dev/null

  result=$(jq -n \
    --argjson index "$index" \
    --argjson oracle "$oracle_item" \
    --argjson observed "$observed" \
    --arg screenshot "$result_name.png" \
    --arg actual_icon_sha "$actual_icon_sha" \
    --argjson mapping_entry "$mapping_entry" \
    --arg expected_virtual_path "$expected_virtual_path" \
    --arg mapping_icon_sha "$mapping_icon_sha" \
    --arg recovered_asset_rel "$recovered_asset_rel" \
    --arg recovered_file_sha "$recovered_file_sha" \
    --arg recovered_file_size "$recovered_file_size" \
    --argjson tooltip_ready "$tooltip_ready" '
      def is_wu_xing: test("^五行属性 (金|木|水|火|土)$");
      ($observed.lines | map(.text)) as $actual_lines
      | ($actual_lines | map(select(is_wu_xing | not))) as $without_wu_xing
      | ($actual_lines | map(select(is_wu_xing))) as $wu_xing
      | ([
          if $tooltip_ready != 1 then "tooltip did not become ready" else empty end,
          if $observed.item.name != $oracle.name then "item name mismatch" else empty end,
          if $observed.item.icon != $oracle.icon then "item icon id mismatch" else empty end,
          if ($oracle.quantity != null) and ($observed.item.quantity != $oracle.quantity) then "item quantity mismatch" else empty end,
          if ($oracle.enchant != null) and ($observed.item.enchant != $oracle.enchant) then "item enchant mismatch" else empty end,
          if $observed.icon.image_present != true then "icon node not painted" else empty end,
          if $observed.icon.image_asset_state != "Loaded" then "icon image not decoded" else empty end,
          if $observed.icon.matches_asset != true then "icon URL does not match item icon id" else empty end,
          if ($mapping_entry | length) == 0 then "icon is absent from recovered BIG mapping" else empty end,
          if $mapping_entry.virtual_path != $expected_virtual_path then "BIG mapping path differs from ItemList inventory image" else empty end,
          if $mapping_icon_sha != $oracle.icon_sha256 then "fixture does not match recovered BIG mapping" else empty end,
          if $recovered_file_sha != $mapping_icon_sha then "checked-out PNG does not match recovered BIG mapping" else empty end,
          if $actual_icon_sha != $mapping_icon_sha then "runtime icon does not match recovered BIG mapping" else empty end,
          if $without_wu_xing != $oracle.lines_without_wu_xing then "tooltip text differs from source/starter-pack oracle" else empty end,
          if ($wu_xing | length) > 1 then "more than one Wu Xing line" else empty end,
          if ($oracle.allow_wu_xing | not) and (($wu_xing | length) != 0) then "unexpected Wu Xing line" else empty end
        ]) as $failures
      | {
          index: $index,
          name: $oracle.name,
          icon: $oracle.icon,
          source_image: $oracle.source_image,
          screenshot: $screenshot,
          quantity: $observed.item.quantity,
          enchant: $observed.item.enchant,
          lines: $observed.lines,
          wu_xing: ($wu_xing[0] // null),
          recovered_asset: {
            path: $recovered_asset_rel,
            virtual_path: $mapping_entry.virtual_path,
            expected_virtual_path: $expected_virtual_path,
            file_id: $mapping_entry.file_id,
            archive: $mapping_entry.archive,
            source_img_sha256: $mapping_entry.source_img_sha256,
            mapping_png_sha256: $mapping_icon_sha,
            checkout_sha256: $recovered_file_sha,
            checkout_size: ($recovered_file_size | tonumber),
            matched: (
              $mapping_entry.virtual_path == $expected_virtual_path and
              $mapping_icon_sha == $oracle.icon_sha256 and
              $recovered_file_sha == $mapping_icon_sha
            )
          },
          icon_sha256_expected: $mapping_icon_sha,
          icon_sha256_actual: $actual_icon_sha,
          icon_sha256_match: ($actual_icon_sha == $mapping_icon_sha),
          failures: $failures,
          passed: (($failures | length) == 0)
        }')
  jq . <<<"$result" > "$hover_output_dir/$result_name.json"
  if [[ $(jq -r '.passed' <<<"$result") == true ]]; then
    hover_item_passed=1
  else
    hover_item_passed=0
  fi
}

# Assert: both kept newcomer items carry the source script oracle. Their item
# set comes from the selected newcomer script and their attributes/images from
# the selected server's ItemList catalogue, independent of the projection.
inventory_hover_ok=1
last_asset_url=""
hover_output_dir="$output_dir/inventory-hover"
mkdir -p "$hover_output_dir"
rm -f "${hover_output_dir:?}"/{starter,pack}-*.{json,png}(N)

catalogue_path="$workspace_root/$(jq -r '.source_catalogue.path' "$hover_oracle")"
newcomer_script_path="$workspace_root/$(jq -r '.source_newcomer_script.path' "$hover_oracle")"
expected_catalogue_sha=$(jq -r '.source_catalogue.sha256' "$hover_oracle")
expected_newcomer_script_sha=$(jq -r '.source_newcomer_script.sha256' "$hover_oracle")
actual_catalogue_sha=$(shasum -a 256 "$catalogue_path" | awk '{print $1}')
actual_newcomer_script_sha=$(shasum -a 256 "$newcomer_script_path" | awk '{print $1}')
icon_manifest_sha=$(shasum -a 256 "$icon_manifest" | awk '{print $1}')
if [[ "$actual_catalogue_sha" != "$expected_catalogue_sha" \
   || "$actual_newcomer_script_sha" != "$expected_newcomer_script_sha" ]]; then
  inventory_hover_ok=0
fi

for entry in $(jq -rc '.starter_policy.bag[] | @base64' "$hover_oracle"); do
  starter_item=$(printf '%s' "$entry" | base64 --decode)
  index=$(jq -r '.index' <<<"$starter_item")
  oracle_index=$(jq -r '.full_tooltip_oracle_index' <<<"$starter_item")
  oracle_item=$(jq -c --argjson index "$oracle_index" '.slots[] | select(.index == $index)' "$hover_oracle")
  hover_bag_item "$index" "$oracle_item" "$(printf 'starter-%02d' "$index")"
  (( hover_item_passed )) || inventory_hover_ok=0
done

# Act: open 新手大礼包 through the real source item menu (right click, 使用).
pack_index=$(jq -r '.starter_policy.bag[] | select(.name == "新手大礼包") | .index' "$hover_oracle")
pack_count=$(jq '.starter_pack.items | length' "$hover_oracle")
pack_opened_ok=1
read -r pack_x pack_y <<<"$(semantic_position "inventory.bag.$pack_index" | jq -r '@tsv')"
"${pw[@]}" click-at --button right "$pack_x" "$pack_y" >/dev/null
if ! "${pw[@]}" wait-until "(JSON.parse(window.xlqy_render()).semantic_ids??[]).includes('inventory.item-menu.action.0')" --timeout 10000 >/dev/null; then
  pack_opened_ok=0
fi
"${pw[@]}" screenshot --filename "$output_dir/03c-pack-menu.png" >/dev/null
click_semantic inventory.item-menu.action.0 >/dev/null

# Assert: the server opens the pack (not the source AddExp script) exactly
# once and the bag holds the complete profession set, mount, pet and pills.
if ! "${pw[@]}" wait-until "(() => { const r=JSON.parse(window.xlqy_render()); const bag=r.window?.inventory?.bag??[]; return !bag.some(cell=>cell.item?.name==='新手大礼包') && r.last_action?.item_name==='新手大礼包' && r.last_action?.kind==='item_use' && r.last_action?.result==='accepted' && bag.filter(cell=>cell.item).length===$(( expected_bag_count - 1 + pack_count )); })()" --timeout 30000 >/dev/null; then
  pack_opened_ok=0
fi
opened_layout=$(inventory_snapshot)
jq . <<<"$opened_layout" > "$output_dir/03c-pack-opened.json"
if ! jq -e --slurpfile oracle "$hover_oracle" '
  ($oracle[0].starter_pack.items) as $items
  | .level == $oracle[0].starter_policy.level and
    .gold == $oracle[0].starter_policy.gold and
    (.equip | length) == 0 and
    ([.bag[] | select(.name != "尺素仙笺") | {name,icon}] | sort) == ([$items[] | {name,icon}] | sort) and
    all(.bag[]; .image_present and .image_asset_state == "Loaded" and .matches_asset)
' <<<"$opened_layout" >/dev/null; then
  pack_opened_ok=0
fi
"${pw[@]}" screenshot --filename "$output_dir/03c-pack-opened.png" >/dev/null

# Assert: every pack item has its exact starter-pack tooltip (神器 极品 满buff,
# 强化 0, bound; 雪刃虎 at level 80, faith 220, 11 stars) and BIG-backed icon.
# Duplicate names (two rings) are matched to bag cells in bag order.
used_indices='[]'
for ((position = 0; position < pack_count; position++)); do
  oracle_item=$(jq -c --argjson position "$position" '.starter_pack.items[$position]' "$hover_oracle")
  name=$(jq -r '.name' <<<"$oracle_item")
  index=$(jq -r --arg name "$name" --argjson used "$used_indices" \
    'first(.bag[] | select(.name == $name and (.index as $i | $used | index($i) | not)) | .index) // empty' <<<"$opened_layout")
  if [[ -z "$index" ]]; then
    inventory_hover_ok=0
    continue
  fi
  used_indices=$(jq -c --argjson index "$index" '. + [$index]' <<<"$used_indices")
  hover_bag_item "$index" "$oracle_item" "$(printf 'pack-%02d' "$position")"
  (( hover_item_passed )) || inventory_hover_ok=0
done

jq -s \
  --arg generated_at "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg game_url "$game_url" \
  --arg catalogue_path "$(jq -r '.source_catalogue.path' "$hover_oracle")" \
  --arg catalogue_sha_expected "$expected_catalogue_sha" \
  --arg catalogue_sha_actual "$actual_catalogue_sha" \
  --arg newcomer_script_path "$(jq -r '.source_newcomer_script.path' "$hover_oracle")" \
  --arg newcomer_script_sha_expected "$expected_newcomer_script_sha" \
  --arg newcomer_script_sha_actual "$actual_newcomer_script_sha" \
  --arg icon_mapping_path "xlqy-game/tools/item-icon-mapping.json" \
  --arg icon_mapping_sha "$icon_manifest_sha" \
  --argjson expected_count "$(( expected_bag_count + pack_count ))" '
    {
      schema_version: 2,
      generated_at: $generated_at,
      game_url: $game_url,
      source: {
        catalogue: {
          path: $catalogue_path,
          expected_sha256: $catalogue_sha_expected,
          actual_sha256: $catalogue_sha_actual,
          matched: ($catalogue_sha_expected == $catalogue_sha_actual)
        },
        newcomer_script: {
          path: $newcomer_script_path,
          expected_sha256: $newcomer_script_sha_expected,
          actual_sha256: $newcomer_script_sha_actual,
          matched: ($newcomer_script_sha_expected == $newcomer_script_sha_actual)
        },
        icon_mapping: {
          path: $icon_mapping_path,
          sha256: $icon_mapping_sha,
          algorithm: "utf8-ascii-lower-fnv1a32-direct-big-entry-v2"
        }
      },
      items: .,
      passed: ((. | length) == $expected_count and all(.[]; .passed))
    }' "$hover_output_dir"/{starter,pack}-*.json(N) > "$hover_output_dir/report.json"
cp "$script_dir/inventory-hover-gallery.html" "$hover_output_dir/index.html"
if ! jq -e '.passed and .source.catalogue.matched and .source.newcomer_script.matched' \
  "$hover_output_dir/report.json" >/dev/null; then
  inventory_hover_ok=0
fi

# The filesystem audit above proves the checked-in bundle. This second pass
# proves that the static asset origin the client actually used (the `/assets/`
# mount of the last decoded icon URL) serves every item icon with those exact
# bytes, not merely the newcomer and pack items currently visible in the bag.
runtime_icon_audit_ok=1
runtime_icon_audit_report="$output_dir/item-icon-http-audit.json"
if [[ -z "${last_asset_url:-}" ]] || ! uv run python "$icon_http_checker" \
  --manifest "$icon_manifest" \
  --static-sample-url "$last_asset_url" \
  --report "$runtime_icon_audit_report" >/dev/null; then
  runtime_icon_audit_ok=0
  if [[ -f "$runtime_icon_audit_report" ]]; then
    jq '{passed, checked_count, passed_count, failure_counts}' \
      "$runtime_icon_audit_report" >&2
  fi
fi

"${pw[@]}" press e
"${pw[@]}" wait-until "!JSON.parse(window.xlqy_render()).window.open.includes('Inventory')" --timeout 10000

# Assert: a real click inside the world viewport produces a navigation request,
# advances the owning-player position, keeps the actor visible on every sampled
# browser frame, and reaches a decoded running-animation frame.
read -r start_x start_y <<<"$("${pw[@]}" eval 'JSON.parse(window.xlqy_render()).player.predicted' | jq -r '@tsv')"
start_movement_probe
click_source 560 360
movement_ok=1
if ! "${pw[@]}" wait-until "(() => { const p=JSON.parse(window.xlqy_render()).player; const dx=p.predicted[0]-${start_x}; const dy=p.predicted[1]-${start_y}; return window.__xlqy_movement_probe?.ended===true && p.last_navigation_request!==null && Math.hypot(dx,dy)>4; })()" --timeout 15000; then
  movement_ok=0
fi
save_movement_probe "$output_dir/03b-movement-probe.json"
if ! movement_probe_passed "$output_dir/03b-movement-probe.json"; then
  movement_ok=0
fi
"${pw[@]}" screenshot --filename "$output_dir/03b-world-movement.png"

# Arrange: reconnect from a fresh page with a wrong password first.
close_game
open_game "$game_url"
wait_screen Login
# The login form publishes its controls only after the screen has painted.
wait_image session.login.background
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='session.login.clear' && n.rect)" --timeout 30000
login_with() {
  click_semantic session.login.clear
  click_semantic session.login.account
  type_canvas "$account"
  click_semantic session.login.password
  type_canvas "$1"
  click_semantic session.login.submit
}

# Assert: the server refuses a registered account's wrong password; the
# client stays on Login and shows the refusal.
wrong_password_refused_ok=1
login_with "$wrong_password"
if ! "${pw[@]}" wait-until "(() => { const s=JSON.parse(window.xlqy_session_state()); return s.screen==='Login' && s.status!=='' && s.characters.length===0; })()" --timeout 30000; then
  wrong_password_refused_ok=0
fi
"${pw[@]}" eval 'window.xlqy_session_state()' | jq -r . > "$output_dir/04-wrong-password.json"
"${pw[@]}" screenshot --filename "$output_dir/04-wrong-password.png"

# Act: log in with the registered password, select the character, and enter.
login_with "$password"
wait_screen CharacterSelect
"${pw[@]}" wait-until "(() => { const s=JSON.parse(window.xlqy_session_state()); return s.characters.length===1 && s.characters[0].name==='$character' && s.characters[0].profession===2 && s.characters[0].gender===1; })()" --timeout 30000
wait_image session.character-select.row.0.portrait
"${pw[@]}" screenshot --filename "$output_dir/04-returning-character-select.png"
click_semantic session.character-select.row.0
click_semantic session.character-select.enter

# Assert: returning login follows the same real selection/entry protocol.
wait_screen Game
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).player.sprite_drawn===true" --timeout 120000
"${pw[@]}" screenshot --filename "$output_dir/05-returning-entry.png"
read -r returning_start_x returning_start_y <<<"$("${pw[@]}" eval 'JSON.parse(window.xlqy_render()).player.predicted' | jq -r '@tsv')"
start_movement_probe
click_source 240 360
if ! "${pw[@]}" wait-until "(() => { const p=JSON.parse(window.xlqy_render()).player; const dx=p.predicted[0]-${returning_start_x}; const dy=p.predicted[1]-${returning_start_y}; return window.__xlqy_movement_probe?.ended===true && p.last_navigation_request!==null && Math.hypot(dx,dy)>4; })()" --timeout 15000; then
  movement_ok=0
fi
save_movement_probe "$output_dir/05a-returning-movement-probe.json"
if ! movement_probe_passed "$output_dir/05a-returning-movement-probe.json"; then
  movement_ok=0
fi
"${pw[@]}" screenshot --filename "$output_dir/05a-returning-movement.png"
"${pw[@]}" eval "JSON.stringify({account:'$account',character:'$character',session:JSON.parse(window.xlqy_session_state()),player:JSON.parse(window.xlqy_render()).player})" | jq -r . > "$output_dir/final-state.json"
close_game

if (( ! inventory_icons_ok || ! starter_layout_ok || ! inventory_hover_ok || ! pack_opened_ok || ! runtime_icon_audit_ok || ! movement_ok || ! wrong_password_refused_ok )); then
  print -u2 "gameplay readiness failed: inventory_icons=$inventory_icons_ok starter_layout=$starter_layout_ok inventory_hover=$inventory_hover_ok pack_opened=$pack_opened_ok runtime_icon_audit=$runtime_icon_audit_ok movement=$movement_ok wrong_password_refused=$wrong_password_refused_ok"
  exit 1
fi

print "Pwright session E2E passed: account=$account character=$character artifacts=$output_dir"
