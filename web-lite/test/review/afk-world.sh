#!/usr/bin/env bash
# Seed a fresh 三飞挂机 test world into a new Redis namespace and (re)start an
# isolated game server for it with a real-time simulation clock.
#   test/review/afk-world.sh <bind ip:port> <web origin> <log file>
set -euo pipefail
bind=$1 origin=$2 log=$3
server_dir=$(cd "$(dirname "$0")/../../../server" && pwd)
ns="xlqy3_phone_afk_$(date +%s)"
storage="redis://127.0.0.1:6379/0#$ns"
fixture="$server_dir/crates/test-world/tests/fixtures/afk-three-ascension.world.json"
work="$(mktemp -d)"
receipt="$work/provenance.json"
# The same Arrange as server/crates/server/tests/afk_browser_e2e.rs: full
# 三飞 equipment, and the trial character on its safe start point.
python3 - "$fixture" "$work/world.json" <<'PY'
import json, sys
world = json.load(open(sys.argv[1]))
gear = [{"slot": s, "item": i, "enchant": 5, "bound": True, "quality": 4, "item_class": 4,
         "appearance_flags": 8388607, "wu_xing": 1, "gem_count": 9}
        for s, i in [("head", "玉蓝珊冠"), ("accessory", "凤凰项链"), ("ring-left", "缘启钻戒"), ("ring-right", "缘启钻戒"),
                     ("wrist", "思雨手镯"), ("body", "玄仙道衣"), ("feet", "冰缕靴"), ("weapon", "炎蛇食妖剑")]]
for account in world["accounts"]:
    character = account["characters"][0]
    character["gender"] = "female"
    character["equipment"] = gear
    if character["location"]["map"] == "试炼幻境":
        character["location"]["x"], character["location"]["y"] = 5536, 7312
json.dump(world, open(sys.argv[2], "w"), ensure_ascii=False)
PY
"$server_dir/target/release/examples/seed_test_world" "$server_dir/../data" "$work/world.json" "$receipt" "$storage" dev phone-review >/dev/null
seed=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['random_seed'])" "$receipt")
clock=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['clock']['unix_ms'])" "$receipt")
pkill -f "server --ws-plain-bind $bind" || true
sleep 1
cd "$server_dir/target/release"
XLQY_WEB_ORIGINS="$origin" RUST_LOG="${XLQY_AFK_RUST_LOG:-info}" nohup ./server --ws-plain-bind "$bind" --data ../../../data --redis-url "$storage" \
  --debug-simulation --debug-clock-unix-ms "$clock" --debug-random-seed "$seed" >"$log" 2>&1 &
for _ in $(seq 1 60); do grep -q "WebSocket server on" "$log" && break; sleep 1; done
curl -sf -X POST "http://$bind/debug/simulation/resume" >/dev/null
echo "test world $ns on ws://$bind/ws"
