#!/bin/bash
set -e

echo "🧹 Stopping all services..."
pkill -9 -f "auth-service|kernel-service|planner-service|executor-service|memory-service" || true
sleep 1

echo "🚀 Starting services from their respective directories..."
BACKEND_DIR="/workspaces/thinkr/thinkr/backend"

# Auth Service
cd "$BACKEND_DIR/services/auth-service"
DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
"$BACKEND_DIR/target/release/auth-service" > /tmp/auth.log 2>&1 &
echo "✅ Auth Service started (PID: $!)"

# Kernel Service  
cd "$BACKEND_DIR/services/kernel-service"
DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
"$BACKEND_DIR/target/release/kernel-service" > /tmp/kernel.log 2>&1 &
echo "✅ Kernel Service started (PID: $!)"

# Planner Service
cd "$BACKEND_DIR/services/planner-service"
DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
"$BACKEND_DIR/target/release/planner-service" > /tmp/planner.log 2>&1 &
echo "✅ Planner Service started (PID: $!)"

# Executor Service
cd "$BACKEND_DIR/services/executor-service"
DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
RUST_LOG=info \
"$BACKEND_DIR/target/release/executor-service" > /tmp/executor.log 2>&1 &
echo "✅ Executor Service started (PID: $!)"

# Memory Service
cd "$BACKEND_DIR/services/memory-service"
DATABASE_URL=postgresql://thinkr:thinkr@localhost:5432/thinkr \
REDIS_URL=redis://localhost:6379 \
QDRANT_URL=http://localhost:6334 \
RUST_LOG=info \
"$BACKEND_DIR/target/release/memory-service" > /tmp/memory.log 2>&1 &
echo "✅ Memory Service started (PID: $!)"

echo ""
echo "⏳ Waiting 5 seconds for services to initialize..."
sleep 5

echo ""
echo "📊 Checking service ports..."
netstat -tuln | grep -E ":(4000|4200|4300|4500|4150)"

echo ""
echo "📊 Checking Redis subscribers..."
docker exec thinkr-redis-1 redis-cli PUBSUB NUMSUB thinkr:bus:workflow

echo ""
echo "🎯 Submitting test goal to Kernel (port 4200)..."
GOAL_RESPONSE=$(curl -s -X POST http://127.0.0.1:4200/start-goal \
  -H "Content-Type: application/json" \
  -d '{"title":"Production Test","description":"Test complete workflow"}')

echo "Response: $GOAL_RESPONSE"
GOAL_ID=$(echo "$GOAL_RESPONSE" | jq -r '.goal_id')
echo "✅ Goal ID: $GOAL_ID"

echo ""
echo "⏳ Waiting 8 seconds for workflow processing..."
sleep 8

echo ""
echo "📊 Checking database..."
echo "--- Goals ---"
docker exec thinkr-postgres-1 psql -U thinkr -d thinkr -c "SELECT goal_id, title, status, created_at FROM goals ORDER BY created_at DESC LIMIT 3;"

echo ""
echo "--- Tasks ---"
docker exec thinkr-postgres-1 psql -U thinkr -d thinkr -c "SELECT task_id, goal_id, task_type, status FROM tasks ORDER BY created_at DESC LIMIT 5;"

echo ""
echo "📋 Checking logs for successful workflow..."
echo "=== Kernel (should show 'Published GoalSubmitted') ==="
grep -i "GoalSubmitted\|Published" /tmp/kernel.log | tail -3 || echo "No matches"

echo ""
echo "=== Planner (should show 'Received GoalSubmitted' and 'Persisted goal') ==="
grep -i "GoalSubmitted\|Persisted\|decompose" /tmp/planner.log | tail -5 || echo "No matches"

echo ""
echo "✅ Test complete!"
echo ""
echo "Full logs:"
echo "  /tmp/auth.log /tmp/kernel.log /tmp/planner.log /tmp/executor.log /tmp/memory.log"
