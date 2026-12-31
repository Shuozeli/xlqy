# Alert relay

A small Rust program on the operator host. It reads the game server's key
numbers over SSH and sends them as OpenTelemetry metrics to a collector, so
that an existing Prometheus and Alertmanager can call somebody. It exists
because on 2026-12-26 the whole server stalled three times, every number was
in the log, and nobody was looking
([report](../../docs/postmortems/2026-12-26-server-stalls.md)).

```text
game host                     operator host             monitoring stack
journal, systemd, /proc  ──►  xlqy-alert-relay  ──►  OpenTelemetry collector
        (ssh, pulled)               (OTLP/HTTP, pushed)  ──► Prometheus ──► Alertmanager ──► chat
```

The game host opens no port, sends nothing by itself, and knows neither the
chat service nor its token.

## What it reads

One SSH connection runs one shell script (`src/source.rs`) for as long as the
connection lasts:

- `journalctl -f` of the server's unit, filtered on the host to the minute
  lines, warnings and errors;
- every 30 seconds one line about the host: `/proc/meminfo`, `/proc/loadavg`,
  `df`, `systemctl show`, and the time of the save file's last write. The save
  itself is never opened.

Player names are not kept, sent or logged. A log line becomes numbers and one
of the fixed reasons in `src/reason.rs`; a new kind of trouble counts as
`other` until it gets a phrase there.

## What it sends

All names start with `xlqy_`; times are in seconds.

| Metrics | Meaning |
| --- | --- |
| `frames_per_minute`, `latest_frame_seconds`, `longest_work_seconds`, `works_per_minute` | The game thread's last minute; 1500 frames are normal |
| `online_players`, `npcs`, `maps`, `instances`, `floor_items`, `npc_routes` | The world |
| `worker_jobs_open`, `worker_jobs_per_minute`, `worker_wait_seconds{share}`, `worker_troubles_per_minute{kind}` | The helper threads |
| `log_lines_per_minute{level,reason}`, `log_lines_total{level,reason}` | Warnings and errors |
| `save_failures_total`, `save_age_seconds` | Saves that failed; time since the save file was written |
| `service_up`, `service_restarts`, `service_memory_bytes` | What systemd says |
| `host_memory_*_bytes`, `host_swap_*_bytes`, `host_disk_*_bytes`, `host_load1` | The host |
| `host_connected`, `last_read_timestamp_seconds`, `relay_heartbeat_timestamp_seconds`, `relay_unreadable_lines_total` | The relay itself |

**No old values.** A number is withdrawn, not repeated, when the connection
ends, the host is silent for 75 seconds, the server is down or was started
again, or its minute line is older than 150 seconds. Withdrawn means OTLP's
"no recorded value", which makes the collector drop the series at once. If the
relay itself is gone, the collector shows its last values for up to five more
minutes; the heartbeat's age gives that away.

After a loss the relay goes on where it stopped reading, at most ten minutes
back, so an error during the loss still counts, once. Trouble while the relay
itself was not running is not counted.

The server does not log how many saves are waiting. It gives a write a time
limit and stops when one fails, which `save_failures_total` counts;
`save_age_seconds` is the second look at it.

## Run it

```bash
cd ops/alert-relay
CARGO_INCREMENTAL=0 cargo build --release
install -Dm 755 target/release/xlqy-alert-relay ~/.local/share/xlqy-alert-relay/bin/xlqy-alert-relay
install -Dm 600 relay.env.example ~/.config/xlqy-alert-relay/relay.env    # then put in the real hosts
install -Dm 644 systemd/xlqy-alert-relay.service ~/.config/systemd/user/xlqy-alert-relay.service
loginctl enable-linger
systemctl --user daemon-reload
systemctl --user enable --now xlqy-alert-relay
journalctl --user -u xlqy-alert-relay -f
```

The user's SSH key must already open the game host; the relay brings no
credential of its own. It binds to no address and tries both connections again
for good, so a network that comes up late after a reboot only delays it.

## Alerts

`alerting/prometheus-rules.yaml` is a `PrometheusRule` of its own. Its header
says how names, texts and severities are chosen. Check it and apply it by hand:

```bash
PROMTOOL=/path/to/promtool alerting/test.sh
kubectl apply -f alerting/prometheus-rules.yaml
kubectl delete -f alerting/prometheus-rules.yaml    # the way back
```

| Alert (all start with 仙侣奇缘) | When | Severity |
| --- | --- | --- |
| 监控没有数据 | The relay's heartbeat is missing or older than 90 s, for 30 s | page |
| 主机连不上 | The relay has no connection for 90 s | page |
| 服务器停机 | systemd says it is not active, for 1 min | page |
| 服务器可能卡死 | Active, but the minute line is missing (150 s old), for 2 min | page |
| 全服严重卡顿 | Under 750 frames in a minute | page |
| 帧数偏低 | Under 1400 frames, two minutes in a row | ticket |
| 世界落后 | The latest frame is over 200 ms late, two minutes in a row | ticket |
| 同一报错太多 | One reason more than 100 times a minute, for 30 s | ticket |
| 存档失败 | Any failed save | ticket |
| 存档可能积压 | Players online and no save written for 5 min | ticket |
| 服务器自己重启过 | systemd started it again after it ended on its own | ticket |
| 主机内存不足 | Under 10% available, for 5 min | ticket |
| 主机硬盘不足 | Under 10% free, for 10 min | ticket |
| 单件工作太久 | One piece of work over 100 ms, three minutes in a row | warning |

## Tests

`cargo test --release` covers the parsing of real-shaped and broken lines, a
restarted server, a lost and a silent host, the message on the wire, and (on
Linux) the real shell script with stand-ins for `journalctl` and `systemctl`.
`alerting/test.sh` plays quiet and bad days against the rules with `promtool`,
the second stall of 2026-12-26 among them.
