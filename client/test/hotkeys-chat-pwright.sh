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
output_dir=$2
if [[ "$game_url" != *"debug-simulation=1"* ]]; then
  print -u2 "hotkeys/chat E2E requires debug-simulation=1 for deterministic F1 setup"
  exit 2
fi
mkdir -p "$output_dir"
output_dir=${output_dir:A}
state_dir="$output_dir/pwright-state"
mkdir -p "$state_dir"
cd "$state_dir"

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

"${pw[@]}" open "$game_url"
tab_open=1
if ! "${pw[@]}" wait-until '(() => { const session=JSON.parse(window.xlqy_session_state()); const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && session.screen === "Game" && r.frame_rendered === true && r.player.sprite_drawn === true && r.actor_sprites.failed === 0 && r.actor_sprites.loaded === r.actor_count; })()' --timeout 120000; then
  # Preserve the real session/render boundary before exiting. A missing or
  # misspelled startup credential must not masquerade as an actor-asset bug.
  "${pw[@]}" eval 'JSON.stringify((()=>{const session=JSON.parse(window.xlqy_session_state());const render=JSON.parse(window.xlqy_render());return{session,render:{frame_rendered:render.frame_rendered,player:render.player,actor_count:render.actor_count,actor_sprites:render.actor_sprites,map:render.map}}})())' \
    | jq -r . > "$output_dir/initial-gate-failure.json"
  "${pw[@]}" screenshot --filename "$output_dir/initial-gate-failure.png" >/dev/null || true
  print -u2 "hotkeys/chat initial game gate failed; see $output_dir/initial-gate-failure.json"
  exit 1
fi
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='hud.action.skill')" --timeout 120000

# Arrange a deterministic source stance. Persisted accounts may reconnect on a
# mount after a previous mount-state scenario, and source Z deliberately does
# not enter meditation while mounted.
if [[ $("${pw[@]}" eval 'JSON.parse(window.xlqy_ui_state()).mounted') == true ]]; then
  "${pw[@]}" press q
  "${pw[@]}" wait-until "!JSON.parse(window.xlqy_ui_state()).mounted && JSON.parse(window.xlqy_render()).player.action==='站立'" --timeout 10000
fi

semantic_position() {
  local semantic_id=$1
  "${pw[@]}" eval "(() => { const r=JSON.parse(window.xlqy_render()); const n=(r.ui_trace?.nodes??[]).find(v=>v.id==='${semantic_id}'); if(!n?.rect) throw new Error('missing ${semantic_id}'); const c=[(n.rect.x+n.rect.width/2)/100,(n.rect.y+n.rect.height/2)/100]; const canvas=document.querySelector('#game').getBoundingClientRect(); const s=Math.min(canvas.width/800,canvas.height/600); return [Math.round(canvas.left+(canvas.width-800*s)/2+c[0]*s),Math.round(canvas.top+(canvas.height-600*s)/2+c[1]*s)]; })()"
}

hover_semantic() {
  local semantic_id=$1
  local x y
  read -r x y <<<"$(semantic_position "$semantic_id" | jq -r '@tsv')"
  "${pw[@]}" hover-at "$x" "$y"
}

click_semantic() {
  local semantic_id=$1
  local x y
  read -r x y <<<"$(semantic_position "$semantic_id" | jq -r '@tsv')"
  "${pw[@]}" click-at "$x" "$y"
}

settle_key_release() {
  # Pwright sends a real CDP key-down/key-up pair. Let egui consume the release
  # before another press of the same key, matching human input cadence without
  # a wall-clock sleep.
  "${pw[@]}" eval 'new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))' >/dev/null
}

# Hover is a real CDP pointer event; the assertion reads the renderer trace.
hover_semantic hud.action.skill
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='hud.action.skill.tooltip' && JSON.stringify(n.paint).includes('角色[A] 技能[S]'))" --timeout 10000
"${pw[@]}" screenshot --filename "$output_dir/00-hud-shortcut-tooltip.png"

# Z is a direct source action, never the action popup. Verify it before other
# commands can intentionally change the authoritative action state.
"${pw[@]}" press z
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).player.action==='打坐' && JSON.parse(window.xlqy_ui_state()).hud_popup!=='Action'" --timeout 10000

# K opens the assistant; Ctrl+K changes the authoritative server-owned running
# state without closing it. The legacy xlqy_ui_state assistant field is only a
# compatibility projection and can lag the FlatBuffers-backed renderer state.
"${pw[@]}" press k
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).windows.some(w=>w.id==='Assistant' && w.open)" --timeout 10000
# Ctrl+K shares the checkbox gates (90041dceb): it is a no-op until the
# server status and saved bindings are synchronized, so wait for that first.
"${pw[@]}" wait-until "(()=>{const a=JSON.parse(window.xlqy_render()).assistant_status_ui;return a.synchronized&&(a.can_start||a.can_stop);})()" --timeout 30000
assistant_before=$("${pw[@]}" eval 'JSON.parse(window.xlqy_render()).assistant_status_ui.running')
"${pw[@]}" press Control+k
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).assistant_status_ui.running !== ${assistant_before}" --timeout 10000

# Leave autonomous movement stopped before exercising a manual combat hotkey.
# This keeps the F1 assertion owned by the keyboard Act below.
if [[ $("${pw[@]}" eval 'JSON.parse(window.xlqy_render()).assistant_status_ui.running') == true ]]; then
  "${pw[@]}" press Control+k
  "${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false" --timeout 10000
fi

# F1 reaches the declared quick-skill slot through the production FlatBuffers
# command path. Arrange one source self-cast skill through the debug-only server
# fixture so a fresh account needs neither a persisted binding nor a selected
# target. The Act remains the real CDP F1 key event.
"${pw[@]}" eval "window.xlqy_cmd('setupskill 道家/剑术/003'); true"
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).hud.quick_skill_ids[0] === '道家/剑术/003'" --timeout 10000
skill_action_before=$("${pw[@]}" eval 'JSON.parse(window.xlqy_render()).last_action_seq')
"${pw[@]}" press F1
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).last_action_seq > ${skill_action_before}" --timeout 10000
"${pw[@]}" wait-until "JSON.stringify(JSON.parse(window.xlqy_render()).last_action).includes('道家/剑术/003')" --timeout 10000
# Source K is open-only; the assistant's Cancel=True close action owns Escape.
"${pw[@]}" press Escape
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).windows.some(w=>w.id==='Assistant' && !w.open)" --timeout 10000

# Alt+3 selects nearby chat without consuming quick item 3. Tab is handled by
# the text inputs while focused.
"${pw[@]}" press Alt+3
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).chat_channel==='附近'" --timeout 10000

click_semantic hud.chat.input
# Canvas text input requires real key events. Pwright's `type` command uses the
# DOM-only CDP insertText primitive, so spell this short probe with `press`.
for key in p w r i g h t c h a t e 2 e; do
  "${pw[@]}" press "$key"
done
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).chat_draft==='pwrightchate2e'" --timeout 10000
"${pw[@]}" press Tab
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).chat_focus==='Target'" --timeout 10000
settle_key_release
"${pw[@]}" press Tab
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).chat_focus==='Draft'" --timeout 10000
settle_key_release
"${pw[@]}" press Enter
"${pw[@]}" wait-until "JSON.parse(window.xlqy_ui_state()).chat_draft===''" --timeout 10000
"${pw[@]}" wait-until "JSON.parse(window.xlqy_render()).chat.some(line=>line.channel===2 && line.text==='pwrightchate2e')" --timeout 10000
"${pw[@]}" screenshot --filename "$output_dir/01-chat-sent.png"

"${pw[@]}" eval 'JSON.stringify((()=>{const ui=JSON.parse(window.xlqy_ui_state());const render=JSON.parse(window.xlqy_render());return{ui,render:{hud:render.hud,player:render.player,last_action:render.last_action,last_action_seq:render.last_action_seq,chat:render.chat,semantic_ids:render.semantic_ids}}})())' \
  | jq -r . > "$output_dir/final-state.json"
print "Pwright hotkeys/chat E2E passed: $output_dir"
