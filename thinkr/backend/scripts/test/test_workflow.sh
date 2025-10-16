#!/bin/bash

# Get backend directory
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
set -e

echo "🧹 Cleaning up previous processes..."
pkill -9 -f "auth-service|kernel-service|planner-service|executor-service|memory-service" || true
sleep 1

echo "🚀 Starting services..."
cd /workspaces/thinkr/thinkr/backend

# Start services in background
DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
./target/release/auth-service > /tmp/auth.log 2>&1 &
echo "✅ Auth Service started (PID: $!)"

DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
./target/release/kernel-service > /tmp/kernel.log 2>&1 &
echo "✅ Kernel Service started (PID: $!)"

DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
./target/release/planner-service > /tmp/planner.log 2>&1 &
echo "✅ Planner Service started (PID: $!)"

DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
./target/release/executor-service > /tmp/executor.log 2>&1 &
echo "✅ Executor Service started (PID: $!)"

DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
QDRANT_URL=http://localhost:6334 \
RUST_LOG=info \
./target/release/memory-service > /tmp/memory.log 2>&1 &
echo "✅ Memory Service started (PID: $!)"

echo "⏳ Waiting 5 seconds for services to initialize..."
sleep 5

echo ""
echo "📊 Checking service ports..."
netstat -tuln | grep -E ":(4000|4200|4300|4500|4150)" || echo "⚠️  Some services may not be listening"

echo ""
echo "📊 Checking Redis subscribers..."
docker exec thinkr-redis-1 redis-cli PUBSUB NUMSUB thinkr:bus:workflow

echo ""
echo "🔑 Generating API key..."
API_KEY=$(curl -s -X POST http://127.0.0.1:4000/register \
  -H "Content-Type: application/json" \
  -d '{"username":"test","password":"test123"}' | jq -r '.api_key')

if [ "$API_KEY" = "null" ] || [ -z "$API_KEY" ]; then
    echo "❌ Failed to generate API key"
    exit 1
fi
echo "✅ API Key: $API_KEY"

echo ""
echo "🎯 Submitting test goal..."
GOAL_RESPONSE=$(curl -s -X POST http://127.0.0.1:4200/start-goal \
  -H "Content-Type: application/json" \
  -d '{"title":"Test Workflow","description":"Test that events flow to database"}')

GOAL_ID=$(echo "$GOAL_RESPONSE" | jq -r '.goal_id')
echo "✅ Goal submitted: $GOAL_ID"

echo ""
echo "⏳ Waiting 5 seconds for workflow processing..."
sleep 5

echo ""
echo "📊 Checking database..."
docker exec thinkr-postgres-1 psql -U thinkr -d thinkr -c "SELECT COUNT(*) as goal_count FROM goals;"
docker exec thinkr-postgres-1 psql -U thinkr -d thinkr -c "SELECT COUNT(*) as task_count FROM tasks;"

echo ""
echo "📋 Recent log excerpts:"
echo "--- Kernel logs ---"
tail -10 /tmp/kernel.log | grep -E "(Published|GoalSubmitted|Redis)" || echo "No relevant kernel logs"
echo ""
echo "--- Planner logs ---"
tail -10 /tmp/planner.log | grep -E "(Received|GoalSubmitted|Persisted)" || echo "No relevant planner logs"

echo ""
echo "✅ Test complete!"
echo ""
echo "📊 Full logs available at:"
echo "  - Auth: /tmp/auth.log"
echo "  - Kernel: /tmp/kernel.log"
echo "  - Planner: /tmp/planner.log"
echo "  - Executor: /tmp/executor.log"
echo "  - Memory: /tmp/memory.log"
