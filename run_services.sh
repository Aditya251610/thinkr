#!/bin/bash

# Set common environment variables
export DATABASE_URL=postgres://thinkr:thinkr@localhost:5432/thinkr
export REDIS_URL=redis://localhost:6379
export QDRANT_URL=http://localhost:6333

# Set service URLs for api-gateway
export AUTH_SERVICE_URL=http://localhost:4000
export SERVICE_KERNEL_URL=http://localhost:4200
export SERVICE_PLANNER_URL=http://localhost:4300
export SERVICE_EXECUTOR_URL=http://localhost:4500
export SERVICE_REASONER_URL=http://localhost:4400
export SERVICE_MEMORY_URL=http://localhost:4150
export SERVICE_MONITOR_URL=http://localhost:4100

cd /workspaces/thinkr/thinkr/backend

# Run services in background
cargo run --bin auth-service &
sleep 2
cargo run --bin api-gateway &
sleep 2
cd /workspaces/thinkr/thinkr/backend/services/kernel-service && cargo run --bin kernel-service &
sleep 2
cd /workspaces/thinkr/thinkr/backend/services/planner-service && cargo run --bin planner-service &
sleep 2
cd /workspaces/thinkr/thinkr/backend/services/executor-service && cargo run --bin executor-service &
sleep 2
cd /workspaces/thinkr/thinkr/backend/services/reasoner-service && cargo run --bin reasoner-service &
sleep 2
cd /workspaces/thinkr/thinkr/backend/services/memory-service && cargo run --bin memory-service &
sleep 2
cd /workspaces/thinkr/thinkr/backend/services/monitor-service && cargo run --bin monitor-service &

echo "All services started"