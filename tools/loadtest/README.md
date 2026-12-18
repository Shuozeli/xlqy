# Headless WASM + Docker Load Test Suite

Drives hundreds to thousands of concurrent headless `xlqy-web-facade` WASM clients (real FlatBuffers protocol + real client state machine over WebSocket) against a resource-constrained local Docker `xlqy3-server` container (`--memory=2g --cpus=2`).

## Prerequisites

1. Docker daemon running.
2. Node.js >= 24 (native `WebSocket` + `worker_threads`).
3. Built `xlqy-web-facade` WASM package:
   ```bash
   cd web-companion && node scripts/build-wasm.mjs
   ```
4. Built local Docker server image:
   ```bash
   docker build --target server -t xlqy3-server:stress .
   ```

## Start the 2G / 2CPU Stress Server

```bash
docker rm -f xlqy-stress-server 2>/dev/null || true
docker run -d --name xlqy-stress-server \
  --memory=2g --cpus=2 --ulimit nofile=65536:65536 \
  -p 17003:7003 \
  -e RUST_LOG=info \
  -e XLQY_STORAGE_URL=sqlite:/tmp/stress.sqlite3 \
  xlqy3-server:stress
```

## Run Load Tests

### 1. Login Burst (1,000 concurrent logins — Argon2id OOM regression test)
```bash
MODE=login-burst BOTS=1000 WORKERS=8 DURATION_SECS=45 node tools/loadtest/run_loadtest.mjs
```

### 2. Full-Combat Headless WASM Load Test (all bots run `assistant_start()`)
```bash
MODE=combat BOTS=100 WORKERS=4 DURATION_SECS=60 node tools/loadtest/run_loadtest.mjs
MODE=combat BOTS=250 WORKERS=8 DURATION_SECS=60 node tools/loadtest/run_loadtest.mjs
MODE=combat BOTS=500 WORKERS=8 DURATION_SECS=60 node tools/loadtest/run_loadtest.mjs
MODE=combat BOTS=1000 WORKERS=8 DURATION_SECS=90 node tools/loadtest/run_loadtest.mjs
```
