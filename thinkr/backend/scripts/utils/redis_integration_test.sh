#!/usr/bin/env bash
set -euo pipefail

# CI-friendly Redis integration test for Planner->Redis->Executor
# Starts Redis, builds planner+executor, runs them with REDIS_URL, posts a plan,
# and asserts the executor processed at least one task by grepping logs.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
REDIS_IMAGE=redis:7
REDIS_NAME=thinkr-integration-redis
REDIS_URL=redis://127.0.0.1:6379
CHANNEL=thinkr:bus:global

LOG_DIR="$ROOT_DIR/../.."
PLANNER_LOG="$ROOT_DIR/../../planner.integration.log"
EXEC_LOG="$ROOT_DIR/../../executor.integration.log"
PLANNER_PID_FILE="$ROOT_DIR/../../planner.integration.pid"
EXEC_PID_FILE="$ROOT_DIR/../../executor.integration.pid"

cleanup() {
  echo "Cleaning up..."
  docker rm -f "$REDIS_NAME" 2>/dev/null || true
  if [[ -f "$PLANNER_PID_FILE" ]]; then kill "$(cat $PLANNER_PID_FILE)" 2>/dev/null || true; fi
  if [[ -f "$EXEC_PID_FILE" ]]; then kill "$(cat $EXEC_PID_FILE)" 2>/dev/null || true; fi
}
trap cleanup EXIT

echo "Starting Redis container..."
docker rm -f $REDIS_NAME 2>/dev/null || true
# If port 6379 is already in use, choose a free host port and map it
HOST_PORT=$(python3 - <<'PY'
import socket
s=socket.socket()
s.bind(("127.0.0.1",0))
port=s.getsockname()[1]
s.close()
print(port)
PY
)
echo "Using host port $HOST_PORT for Redis"
docker run -d --name $REDIS_NAME -p ${HOST_PORT}:6379 $REDIS_IMAGE >/dev/null
# update REDIS_URL to point to the chosen host port
REDIS_URL="redis://127.0.0.1:${HOST_PORT}"

echo "Building planner+executor..."
cd "$ROOT_DIR"
cargo build -p planner-service -p executor-service --quiet

# start executor with REDIS_URL and SERVICE_NAME
echo "Starting executor..."
pkill -f executor-service || true
REDIS_URL=$REDIS_URL SERVICE_NAME=executor nohup "$ROOT_DIR/target/debug/executor-service" &> "$EXEC_LOG" & echo $! > "$EXEC_PID_FILE"

# start planner with REDIS_URL and SERVICE_NAME
echo "Starting planner..."
pkill -f planner-service || true
REDIS_URL=$REDIS_URL SERVICE_NAME=planner nohup "$ROOT_DIR/target/debug/planner-service" &> "$PLANNER_LOG" & echo $! > "$PLANNER_PID_FILE"

# wait for planner health
echo "Waiting for planner HTTP on 127.0.0.1:4300 (timeout 20s)..."
for i in {1..40}; do
  if curl -sS http://127.0.0.1:4300/health >/dev/null 2>&1; then
    echo "planner is up"
    break
  fi
  sleep 0.5
done

GOAL_ID=ciredis-$(date +%s)
echo "Posting plan to planner HTTP endpoint..."
RESP=$(curl -sS -X POST -H "Content-Type: application/json" http://127.0.0.1:4300/plan -d "{\"goal_id\":\"$GOAL_ID\", \"title\":\"Redis CI PoC\", \"description\":\"Test Planner->Executor via Redis (CI)\"}") || true
echo "Planner response: $RESP"

# Wait up to 20 seconds for executor log to show at least one received task
echo "Waiting for executor to process tasks (timeout 20s)..."
FOUND=0
for i in {1..40}; do
  if grep -q "Executor received task for execution, goal_id: $GOAL_ID" "$EXEC_LOG"; then
    FOUND=1
    break
  fi
  sleep 0.5
done

if [[ $FOUND -eq 1 ]]; then
  echo "SUCCESS: Executor processed tasks for goal $GOAL_ID"
  exit 0
else
  echo "FAIL: Executor did not process tasks for goal $GOAL_ID"
  echo "--- Last 200 lines of executor log ---"
  tail -n 200 "$EXEC_LOG" || true
  echo "--- Last 200 lines of planner log ---"
  tail -n 200 "$PLANNER_LOG" || true
  exit 2
fi
