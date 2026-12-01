#!/bin/zsh
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

if (( $# < 3 )); then
  print -u2 "usage: $0 <player-a-url> <player-b-url> <output-directory>"
  exit 2
fi

player_a_url=$1
player_b_url=$2
output_dir=${3:A}
state_root="$output_dir/pwright-state-$$"
script_dir=${0:A:h}
mkdir -p "$output_dir" "$state_root/alpha"

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status

pwright_for() {
  local role=$1
  shift
  (cd "$state_root/$role" && pwright --cdp "$xlqy_cdp_url" "$@")
}

eval_for() {
  local role=$1
  shift
  pwright_for "$role" eval "$*"
}

wait_for() {
  local role=$1
  local expression=$2
  pwright_for "$role" wait-until "$expression" --timeout 120000
}

semantic_position() {
  local role=$1
  local semantic_id=$2
  eval_for "$role" "(() => { const r=JSON.parse(window.xlqy_render()); const n=(r.ui_trace?.nodes??[]).find(v=>v.id==='${semantic_id}'); if(!n?.rect) throw new Error('missing ${semantic_id}'); const c=[(n.rect.x+n.rect.width/2)/100,(n.rect.y+n.rect.height/2)/100]; const canvas=document.querySelector('#game').getBoundingClientRect(); const s=Math.min(canvas.width/800,canvas.height/600); return [Math.round(canvas.left+(canvas.width-800*s)/2+c[0]*s),Math.round(canvas.top+(canvas.height-600*s)/2+c[1]*s)]; })()"
}

hold_modifier() {
  uv run -q --with websockets python -I "$script_dir/cdp-hold-modifier.py" "$state_root/$1" "$2" "$3"
}

click_semantic() {
  local role=$1
  local semantic_id=$2
  local button=${3:-left}
  local modifier=${4:-}
  local x y
  read -r x y <<<"$(semantic_position "$role" "$semantic_id" | jq -r '@tsv')"
  if [[ -n "$modifier" ]]; then
    # `click-at --modifier` releases the key in the same game frame as the
    # click; hold it across commands like a player does.
    hold_modifier "$role" down "$modifier"
    pwright_for "$role" click-at "$x" "$y" --button "$button"
    hold_modifier "$role" up "$modifier"
  else
    pwright_for "$role" click-at "$x" "$y" --button "$button"
  fi
}

send_chat() {
  local role=$1
  local channel=$2
  local sender=$3
  local text_value=$4
  local sender_json text_json
  sender_json=$(jq -Rn --arg value "$sender" '$value')
  text_json=$(jq -Rn --arg value "$text_value" '$value')
  click_semantic "$role" "hud.chat.channel.${channel}"
  click_semantic "$role" hud.chat.input
  wait_for "$role" "JSON.parse(window.xlqy_ui_state()).chat_focus==='Draft'"
  pwright_for "$role" type "$text_value"
  wait_for "$role" "JSON.parse(window.xlqy_ui_state()).chat_draft===${text_json}"
  pwright_for "$role" press Enter
  wait_for "$role" "JSON.parse(window.xlqy_ui_state()).chat_draft===''"
  wait_for "$role" "JSON.parse(window.xlqy_render()).chat.some(line=>line.from===${sender_json} && line.text===${text_json})"
}

wait_chat_from() {
  local role=$1
  local sender=$2
  local text_value=$3
  local sender_json text_json
  sender_json=$(jq -Rn --arg value "$sender" '$value')
  text_json=$(jq -Rn --arg value "$text_value" '$value')
  wait_for "$role" "JSON.parse(window.xlqy_render()).chat.some(line=>line.from===${sender_json} && line.text===${text_json})"
}

open_sender_menu() {
  local role=$1
  local sender=$2
  local sender_json index
  sender_json=$(jq -Rn --arg value "$sender" '$value')
  index=$(eval_for "$role" "(() => { const lines=JSON.parse(window.xlqy_render()).chat.filter(line=>line.channel<=5).slice(-7); for(let i=lines.length-1;i>=0;i-=1){if(lines[i].from===${sender_json}) return i;} throw new Error('missing visible chat sender'); })()")
  click_semantic "$role" "hud.chat.log.${index}.sender" right Control
  wait_for "$role" "(() => { const ui=JSON.parse(window.xlqy_ui_state()); const node=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(value=>value.id==='hud.chat.player-menu'); return ui.chat_player_menu===${sender_json} && node?.rect?.x===ui.chat_player_menu_anchor[0]*100 && node?.rect?.y===ui.chat_player_menu_anchor[1]*100 && node?.rect?.width===4000 && node?.rect?.height===7500; })()"
}

# Reads from the test-only render projection are permitted for coordinates and
# assertions; state-changing test hooks are not.
if rg -n "xlqy_(ui|cmd)\\(" "${0:A}" "${0:A:h}/chat-social-menu-peer.yaml"; then
  print -u2 'chat/social browser E2E contains a forbidden state-injection action'
  exit 1
fi

pwright_for alpha open "$player_a_url"
alpha_name=${XLQY_SOCIAL_ALPHA_NAME:-社交甲}
beta_name=${XLQY_SOCIAL_BETA_NAME:-社交乙}
wait_for alpha "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && r.frame_rendered === true && r.hud?.name==='${alpha_name}' && r.player.sprite_drawn === true && r.actor_sprites.failed === 0 && r.actor_sprites.loaded === r.actor_count; })()"
wait_for alpha "(() => { const nodes=JSON.parse(window.xlqy_render()).ui_trace.nodes; const rect=id=>nodes.find(value=>value.id===id)?.rect; const chat=rect('hud.chat-log.scroll.up'); const system=rect('hud.system-log.scroll.up'); return chat?.x===0 && chat?.y===39000 && chat?.width===1100 && chat?.height===1100 && system?.x===0 && system?.y===49100 && system?.width===1100 && system?.height===1100; })()"

# The peer uses an isolated Chrome context inside the same dedicated Pwright CDP browser.
peer_recipe="${0:A:h}/chat-social-menu-peer.yaml"
PWRIGHT_EPHEMERAL_PROXY_SERVER=http://127.0.0.1:9 \
PWRIGHT_EPHEMERAL_PROXY_BYPASS_LIST='*' \
  pwright --cdp "$xlqy_cdp_url" script run "$peer_recipe" \
    --param "player_url=${player_b_url}" \
    --param "player_name=${beta_name}" \
    --param "peer_name=${alpha_name}" \
    >"$output_dir/beta-script.json" 2>"$output_dir/beta-script.log" &
peer_pid=$!
trap 'kill "$peer_pid" 2>/dev/null || true' EXIT

# 私聊：乙用输入框发公聊，甲右键人名点“私聊”，再用输入框回话。
wait_chat_from alpha "$beta_name" beta-public-e2e
# 原版不会让普通右键触发玩家菜单；必须按住 Ctrl。
sender_index=$(eval_for alpha "(() => { const lines=JSON.parse(window.xlqy_render()).chat.filter(line=>line.channel<=5).slice(-7); for(let i=lines.length-1;i>=0;i-=1){if(lines[i].from==='${beta_name}') return i;} throw new Error('missing visible chat sender'); })()")
click_semantic alpha "hud.chat.log.${sender_index}.sender" right
sleep 1
if [[ "$(eval_for alpha "JSON.parse(window.xlqy_ui_state()).chat_player_menu")" != null ]]; then
  print -u2 'plain right-click incorrectly opened the source Ctrl-only chat menu'
  exit 1
fi
open_sender_menu alpha "$beta_name"
pwright_for alpha screenshot --filename "$output_dir/00-chat-player-menu.png"
click_semantic alpha hud.chat.player-menu.0
wait_for alpha "JSON.parse(window.xlqy_ui_state()).chat_channel==='私聊' && JSON.parse(window.xlqy_ui_state()).chat_target==='${beta_name}'"
send_chat alpha private "$alpha_name" alpha-private-e2e
wait_chat_from alpha "$beta_name" beta-private-e2e

# 好友：甲从同一右键菜单发请求；乙在提示框点“接受”。
open_sender_menu alpha "$beta_name"
click_semantic alpha hud.chat.player-menu.1
wait_for alpha "JSON.parse(window.xlqy_render()).chat.some(line=>line.text==='${beta_name}成为了你的好友')"
pwright_for alpha press f
wait_for alpha "JSON.parse(window.xlqy_render()).window?.friend?.entries?.some(entry=>entry.name==='${beta_name}')"
pwright_for alpha screenshot --filename "$output_dir/01-friend-accepted.png"
pwright_for alpha press f

# 组队：甲先在组队栏点“新建队伍”（f99c407b0 / SOC-07 起邀请需要自己带队），
# 再邀请，乙点击接受，甲打开组队栏确认双方成员。
pwright_for alpha press d
wait_for alpha "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(node=>node.id==='team.action.0')"
click_semantic alpha team.action.0
wait_for alpha "JSON.parse(window.xlqy_render()).team_state?.is_leader===true"
pwright_for alpha press d
open_sender_menu alpha "$beta_name"
click_semantic alpha hud.chat.player-menu.3
pwright_for alpha press d
wait_for alpha "['${alpha_name}','${beta_name}'].every(name=>JSON.parse(window.xlqy_render()).window?.team?.members?.some(member=>member.name===name))"
pwright_for alpha screenshot --filename "$output_dir/02-team-accepted.png"
pwright_for alpha press d
# 组队列表 HUD（Team.cpp DrawList）：右侧 x=664 每人一行，原版图、名字、血条，队长名为 0xfff0 色。
wait_for alpha "(() => { const nodes=JSON.parse(window.xlqy_render()).ui_trace.nodes; const rows=nodes.filter(n=>/^hud\\.team-list\\.[0-9]+\\.name$/.test(n.id)); const name=id=>rows.find(n=>n.id===id)?.paint?.[0]; const row=id=>nodes.find(n=>n.id===id); return rows.length===2 && name('hud.team-list.0.name')?.value==='${alpha_name}' && name('hud.team-list.0.name')?.role==='team-leader' && name('hud.team-list.1.name')?.value==='${beta_name}' && row('hud.team-list.0')?.rect?.x===66400 && row('hud.team-list.1')?.rect?.y===row('hud.team-list.0')?.rect?.y+3600 && ['hud.team-list.0','hud.team-list.1','hud.team-list.0.life'].every(id=>row(id)?.components?.image_asset_state==='Loaded'); })()"
pwright_for alpha screenshot --filename "$output_dir/02b-team-list-hud.png"
# 右键队员行：队长看到 私聊/踢出/移交/离开；点“私聊”选中私聊目标。
click_semantic alpha hud.team-list.1 right
wait_for alpha "(() => { const ui=JSON.parse(window.xlqy_ui_state()); const labels=JSON.parse(window.xlqy_render()).ui_trace.nodes.filter(n=>/^hud\\.player-menu\\.[0-9]+$/.test(n.id)).sort((a,b)=>a.rect.y-b.rect.y).map(n=>n.paint?.[0]?.value); return ui.player_menu?.name==='${beta_name}' && labels.join()==='私聊,踢出,移交,离开'; })()"
click_semantic alpha hud.player-menu.0
wait_for alpha "JSON.parse(window.xlqy_ui_state()).chat_channel==='私聊' && JSON.parse(window.xlqy_ui_state()).chat_target==='${beta_name}' && JSON.parse(window.xlqy_ui_state()).player_menu===null"
# Chinese text so the source CheckText repeat guard ignores it for later ASCII lines.
send_chat alpha private "$alpha_name" 组队栏私聊

# 屏蔽：甲右键乙点“屏蔽”，在屏蔽页确认，再验证乙的真输入不会到达。
open_sender_menu alpha "$beta_name"
click_semantic alpha hud.chat.player-menu.2
pwright_for alpha press f
wait_for alpha "JSON.parse(window.xlqy_render()).semantic_ids.includes('friend.tab.2')"
click_semantic alpha friend.tab.2
wait_for alpha "JSON.parse(window.xlqy_render()).window?.friend?.entries?.some(entry=>entry.name==='${beta_name}')"
pwright_for alpha screenshot --filename "$output_dir/03-player-blocked.png"
pwright_for alpha press f

# Source CheckText refuses a line sharing over half its bytes with one sent in
# the last 60 s, so these world lines avoid the letters of earlier ones.
send_chat alpha world "$alpha_name" block-now
sleep 2
if [[ "$(eval_for alpha "JSON.parse(window.xlqy_render()).chat.some(line=>line.from==='${beta_name}' && line.text==='屏蔽后不应到达')")" == true ]]; then
  print -u2 'blocked player chat reached the recipient'
  exit 1
fi

send_chat alpha world "$alpha_name" fin-xyz
wait "$peer_pid"
trap - EXIT

# 输入历史：右键消息框打开原版 ChatBoxLog，并从最近记录回填草稿。
click_semantic alpha hud.chat.input right
wait_for alpha "(() => { const ui=JSON.parse(window.xlqy_ui_state()); const rect=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(value=>value.id==='hud.chat.history.draft')?.rect; return ui.chat_history_menu==='Draft' && rect?.x===18200 && rect?.y===43800 && rect?.width===32500 && rect?.height===14000; })()"
pwright_for alpha screenshot --filename "$output_dir/04-chat-draft-history.png"
click_semantic alpha hud.chat.history.draft.row.0
wait_for alpha "JSON.parse(window.xlqy_ui_state()).chat_draft==='fin-xyz'"

eval_for alpha "JSON.stringify({ui:JSON.parse(window.xlqy_ui_state()),render:JSON.parse(window.xlqy_render())})" | jq -r . > "$output_dir/final-alpha.json"
print "Pwright chat/social user-journey E2E passed: $output_dir"
