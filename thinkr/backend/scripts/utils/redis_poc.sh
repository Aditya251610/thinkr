#!/usr/bin/env bash
set -euo pipefail

REDIS_IMAGE=redis:7
REDIS_NAME=thinkr-redis-poc
REDIS_URL=redis://127.0.0.1:6379
CHANNEL=thinkr:bus:global

echo "Starting Redis container..."
docker rm -f $REDIS_NAME 2>/dev/null || true
docker run -d --name $REDIS_NAME -p 6379:6379 $REDIS_IMAGE

echo "Building services..."
cd /workspaces/thinkr/thinkr/backend
cargo build -p planner-service -p executor-service -q

echo "Starting executor with REDIS_URL..."
pkill -f executor-service || true
REDIS_URL=$REDIS_URL SERVICE_NAME=executor nohup /workspaces/thinkr/thinkr/backend/target/debug/executor-service &> /workspaces/thinkr/executor.redis.log & echo $! > /workspaces/thinkr/executor.redis.pid

echo "Starting planner with REDIS_URL..."
pkill -f planner-service || true
REDIS_URL=$REDIS_URL SERVICE_NAME=planner nohup /workspaces/thinkr/thinkr/backend/target/debug/planner-service &> /workspaces/thinkr/planner.redis.log & echo $! > /workspaces/thinkr/planner.redis.pid

# wait for planner HTTP to become available
echo "Waiting for planner HTTP on 127.0.0.1:4300..."
for i in {1..20}; do
	if nc -z 127.0.0.1 4300; then
		echo "planner is up"
		break
	fi
	sleep 0.5
done

GOAL_ID=dbredis-$(date +%s)
echo "Posting plan to planner HTTP endpoint..."
curl -sS -X POST -H "Content-Type: application/json" http://127.0.0.1:4300/plan -d "{\"goal_id\":\"$GOAL_ID\", \"title\":\"Redis PoC\", \"description\":\"Test Planner->Executor via Redis\"}" || true

echo "Tailing executor log (30s):"
tail -n +1 -f /workspaces/thinkr/executor.redis.log &
TAILPID=$!
sleep 30
kill $TAILPID || true

echo "Done. Logs: /workspaces/thinkr/executor.redis.log and /workspaces/thinkr/planner.redis.log"
