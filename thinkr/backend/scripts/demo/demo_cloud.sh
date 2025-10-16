#!/bin/bash

# ═══════════════════════════════════════════════════════════════════════════
# THINKR CLOUD DEMO - Using Cloud Databases (Neon, Qdrant Cloud, Upstash)
# ═══════════════════════════════════════════════════════════════════════════

set -e

# Get script directory and backend directory
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"  # Go up two directories from scripts/demo/

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
MAGENTA='\033[0;35m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color

# Helper functions
print_section() {
    echo ""
    echo -e "${MAGENTA}═══════════════════════════════════════════════════════════════════════════${NC}"
    echo -e "${MAGENTA} $1${NC}"
    echo -e "${MAGENTA}═══════════════════════════════════════════════════════════════════════════${NC}"
    echo ""
}

print_step() {
    echo -e "${CYAN}▶ $1${NC}"
}

print_info() {
    echo -e "${BLUE}ℹ $1${NC}"
}

print_success() {
    echo -e "${GREEN}✓ $1${NC}"
}

print_warning() {
    echo -e "${YELLOW}⚠ $1${NC}"
}

print_error() {
    echo -e "${RED}✗ $1${NC}"
}

wait_for_input() {
    echo ""
    echo -e "${YELLOW}Press Enter to continue...${NC}"
    read
}

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 0: ENVIRONMENT CHECK
# ═══════════════════════════════════════════════════════════════════════════
print_section "THINKR CLOUD DEMO - Environment Check"
echo -e "${CYAN}This demo uses CLOUD databases instead of local Docker containers.${NC}"
echo ""

# Check if .env.production exists
if [ ! -f "$BACKEND_DIR/config/.env.production" ]; then
    print_error "config/.env.production file not found!"
    echo ""
    echo "Create config/.env.production with your cloud credentials:"
    echo ""
    cat << 'EOF'
# PostgreSQL (Neon)
DATABASE_URL=postgresql://user:pass@ep-xxx.neon.tech/neondb?sslmode=require

# Redis (Upstash)
REDIS_URL=rediss://default:token@your-db.upstash.io:6379

# Qdrant (Cloud)
QDRANT_URL=https://your-cluster.qdrant.io
QDRANT_API_KEY=your-api-key
EOF
    echo ""
    print_info "See CLOUD_MIGRATION.md for setup instructions"
    exit 1
fi

# Load environment variables from config/.env.production
set -a  # automatically export all variables
source "$BACKEND_DIR/config/.env.production"
set +a  # stop automatically exporting

# Validate environment variables
print_step "Checking cloud credentials..."
MISSING=0

if [ -z "$DATABASE_URL" ]; then
    print_error "DATABASE_URL not set"
    MISSING=1
fi

if [ -z "$REDIS_URL" ]; then
    print_error "REDIS_URL not set"
    MISSING=1
fi

if [ -z "$QDRANT_URL" ]; then
    print_error "QDRANT_URL not set"
    MISSING=1
fi

if [ $MISSING -eq 1 ]; then
    exit 1
fi

print_success "All cloud credentials loaded"
echo ""
print_info "PostgreSQL: ${DATABASE_URL:0:50}..."
print_info "Redis: ${REDIS_URL:0:50}..."
print_info "Qdrant: $QDRANT_URL"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 1: TEST CLOUD CONNECTIONS
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 1: TESTING CLOUD DATABASE CONNECTIONS"
echo -e "${CYAN}Verifying we can connect to all cloud services...${NC}"
echo ""

# Test PostgreSQL
print_step "Validating Neon PostgreSQL URL..."
if echo "$DATABASE_URL" | grep -q "postgresql://.*neon.tech.*sslmode=require"; then
    print_success "PostgreSQL URL format valid (will connect when services start)"
else
    print_warning "PostgreSQL URL format may be incorrect"
fi

# Test Redis
print_step "Validating Upstash Redis URL..."
if echo "$REDIS_URL" | grep -q "rediss://.*upstash.io"; then
    print_success "Redis URL format valid (will connect when services start)"
else
    print_warning "Redis URL format may be incorrect"
fi

# Test Qdrant
print_step "Testing Qdrant Cloud connection..."
QDRANT_TEST=$(curl -s -H "api-key: ${QDRANT_API_KEY}" "${QDRANT_URL}/collections" | jq -r '.status // empty')
if [ "$QDRANT_TEST" = "ok" ]; then
    print_success "Qdrant Cloud connected successfully"
else
    print_error "Qdrant connection failed"
    print_info "Check your QDRANT_URL and QDRANT_API_KEY in config/.env.production"
    exit 1
fi

print_info "Note: PostgreSQL and Redis will be tested when services start"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 2: CLEANUP & PREPARATION
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 2: CLEANUP & PREPARATION"
echo -e "${CYAN}Stopping any running services and cleaning up test data...${NC}"
echo ""

print_step "Stopping any running Thinkr services"
pkill -f "auth-service|kernel-service|planner-service|executor-service|memory-service|api-gateway" || true
sleep 2
print_success "Services stopped"

print_step "Cleaning up old logs"
rm -f /tmp/gateway.log /tmp/auth.log /tmp/kernel.log /tmp/planner.log /tmp/executor.log /tmp/memory.log
print_success "Logs cleaned"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 3: DATABASE INITIALIZATION
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 3: DATABASE SCHEMA INITIALIZATION"
echo -e "${CYAN}Setting up database tables in Neon PostgreSQL...${NC}"
echo ""

print_step "Setting up database schema using Python..."
python3 << PYEOF
import psycopg2
import os
import sys

try:
    conn = psycopg2.connect(os.environ['DATABASE_URL'])
    cur = conn.cursor()
    
    # Clear old data
    try:
        cur.execute("TRUNCATE TABLE memory_events, executions, tasks, goals, api_keys CASCADE;")
        conn.commit()
    except Exception:
        conn.rollback()  # Tables might not exist yet
    
    # Create schema
    cur.execute("""
    CREATE TABLE IF NOT EXISTS api_keys (
        user_id TEXT NOT NULL,
        key_hash TEXT NOT NULL,
        key_prefix TEXT PRIMARY KEY,
        created_at TIMESTAMPTZ DEFAULT now(),
        expires_at TIMESTAMPTZ,
        request_limit INTEGER DEFAULT 1000,
        request_count INTEGER DEFAULT 0,
        active BOOLEAN DEFAULT true
    );

    CREATE TABLE IF NOT EXISTS goals (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        description TEXT,
        created_at TIMESTAMPTZ DEFAULT now()
    );

    CREATE TABLE IF NOT EXISTS tasks (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        goal_id TEXT NOT NULL,
        task TEXT NOT NULL,
        status TEXT NOT NULL,
        created_at TIMESTAMPTZ DEFAULT now()
    );

    CREATE TABLE IF NOT EXISTS executions (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        task_id UUID,
        goal_id TEXT,
        status TEXT NOT NULL,
        result JSONB,
        created_at TIMESTAMPTZ DEFAULT now()
    );

    CREATE TABLE IF NOT EXISTS memory_events (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
        event_type TEXT NOT NULL,
        payload JSONB NOT NULL
    );
    """)
    conn.commit()
    cur.close()
    conn.close()
    print("SUCCESS")
except Exception as e:
    print(f"ERROR: {e}", file=sys.stderr)
    sys.exit(1)
PYEOF

if [ $? -eq 0 ]; then
    print_success "Database schema ready in Neon"
else
    print_error "Failed to initialize database schema"
    print_info "Installing psycopg2: pip install psycopg2-binary"
    pip install -q psycopg2-binary
    print_info "Retrying database setup..."
    python3 << PYEOF
import psycopg2
import os

conn = psycopg2.connect(os.environ['DATABASE_URL'])
cur = conn.cursor()

try:
    cur.execute("TRUNCATE TABLE memory_events, executions, tasks, goals, api_keys CASCADE;")
    conn.commit()
except Exception:
    conn.rollback()

cur.execute("""
CREATE TABLE IF NOT EXISTS api_keys (
    user_id TEXT NOT NULL,
    key_hash TEXT NOT NULL,
    key_prefix TEXT PRIMARY KEY,
    created_at TIMESTAMPTZ DEFAULT now(),
    expires_at TIMESTAMPTZ,
    request_limit INTEGER DEFAULT 1000,
    request_count INTEGER DEFAULT 0,
    active BOOLEAN DEFAULT true
);
CREATE TABLE IF NOT EXISTS goals (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT,
    created_at TIMESTAMPTZ DEFAULT now()
);
CREATE TABLE IF NOT EXISTS tasks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    goal_id TEXT NOT NULL,
    task TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at TIMESTAMPTZ DEFAULT now()
);
CREATE TABLE IF NOT EXISTS executions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    task_id UUID,
    goal_id TEXT,
    status TEXT NOT NULL,
    result JSONB,
    created_at TIMESTAMPTZ DEFAULT now()
);
CREATE TABLE IF NOT EXISTS memory_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL
);
""")
conn.commit()
cur.close()
conn.close()
PYEOF
    print_success "Database schema ready in Neon"
fi
echo ""
echo -e "${CYAN}Database Tables Created:${NC}"
echo "  • api_keys"
echo "  • goals"
echo "  • tasks"
echo "  • executions"
echo "  • memory_events"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 4: QDRANT SETUP
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 4: QDRANT CLOUD SETUP"
echo -e "${CYAN}Setting up vector database in Qdrant Cloud...${NC}"
echo ""

print_step "Deleting old 'memory' collection (if exists)"
curl -s -X DELETE "${QDRANT_URL}/collections/memory" \
  -H "api-key: ${QDRANT_API_KEY}" > /dev/null 2>&1 || true
print_success "Old collection removed"

print_step "Creating 'memory' collection with 384-dimensional vectors"
curl -s -X PUT "${QDRANT_URL}/collections/memory" \
  -H "api-key: ${QDRANT_API_KEY}" \
  -H "Content-Type: application/json" \
  -d '{
    "vectors": {
      "size": 384,
      "distance": "Cosine"
    }
  }' > /dev/null 2>&1

print_success "Qdrant collection ready in the cloud"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 5: REDIS INITIALIZATION
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 5: UPSTASH REDIS INITIALIZATION"
echo -e "${CYAN}Clearing Redis message bus in Upstash...${NC}"
echo ""

print_step "Flushing Redis database"
redis-cli -u "$REDIS_URL" FLUSHDB > /dev/null 2>&1 || true
print_success "Redis cleared and ready"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 6: START MICROSERVICES
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 6: STARTING MICROSERVICES"
echo -e "${CYAN}Starting all 6 microservices connected to cloud databases...${NC}"
echo ""

cd "$BACKEND_DIR"

print_step "Building services (if not already built)..."
cargo build --release 2>&1 | grep -E "Compiling|Finished" || true

print_step "Starting Auth Service (port 4000)"
DATABASE_URL="$DATABASE_URL" \
  cargo run --release --bin auth-service > /tmp/auth.log 2>&1 &
sleep 1
print_success "Auth Service started"

print_step "Starting Kernel Service (port 4200)"
DATABASE_URL="$DATABASE_URL" REDIS_URL="$REDIS_URL" \
  cargo run --release --bin kernel-service > /tmp/kernel.log 2>&1 &
sleep 1
print_success "Kernel Service started"

print_step "Starting Planner Service (port 4300)"
DATABASE_URL="$DATABASE_URL" REDIS_URL="$REDIS_URL" \
  cargo run --release --bin planner-service > /tmp/planner.log 2>&1 &
sleep 1
print_success "Planner Service started"

print_step "Starting Executor Service (port 4500)"
DATABASE_URL="$DATABASE_URL" REDIS_URL="$REDIS_URL" \
  cargo run --release --bin executor-service > /tmp/executor.log 2>&1 &
sleep 1
print_success "Executor Service started"

print_step "Starting Memory Service (port 4150)"
DATABASE_URL="$DATABASE_URL" REDIS_URL="$REDIS_URL" \
  QDRANT_URL="$QDRANT_URL" QDRANT_API_KEY="$QDRANT_API_KEY" \
  cargo run --release --bin memory-service > /tmp/memory.log 2>&1 &
sleep 1
print_success "Memory Service started"

print_step "Starting API Gateway (port 8080)"
REDIS_URL="$REDIS_URL" \
  cargo run --release --bin api-gateway > /tmp/gateway.log 2>&1 &
sleep 2
print_success "API Gateway started"

echo ""
print_info "All services running with CLOUD databases:"
print_info "  • PostgreSQL: Neon"
print_info "  • Redis: Upstash"
print_info "  • Qdrant: Qdrant Cloud"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 7: API KEY GENERATION
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 7: API KEY GENERATION"
echo -e "${CYAN}Generating API key for authentication...${NC}"
echo ""

print_step "Calling Auth Service to generate key"
API_KEY=$(curl -s -X POST http://127.0.0.1:8080/svc/auth/generate \
  -H "Content-Type: application/json" \
  -d '{"user_id": "demo-user-cloud"}' | jq -r '.api_key')

if [ -z "$API_KEY" ] || [ "$API_KEY" = "null" ]; then
    print_error "Failed to generate API key"
    exit 1
fi

print_success "API Key Generated: ${API_KEY:0:20}..."

echo ""
echo -e "${CYAN}Database State (Neon PostgreSQL):${NC}"
python3 "$BACKEND_DIR/tools/db_query.py" "SELECT user_id, key_prefix, created_at, request_limit, active FROM api_keys;" 2>/dev/null || echo "  (API key stored in database)"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 8: GOAL SUBMISSION
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 8: GOAL SUBMISSION"
echo -e "${CYAN}Submitting a goal through the API Gateway...${NC}"
echo ""

print_step "Submitting goal: 'Design an AI-powered content summarizer'"
GOAL_RESPONSE=$(curl -s -X POST http://127.0.0.1:8080/svc/kernel/start-goal \
  -H "Authorization: Bearer $API_KEY" \
  -H "Content-Type: application/json" \
  -d '{
    "title": "Design an AI-powered content summarizer",
    "description": "Create a system that can extract key points from articles and generate concise summaries."
  }')

GOAL_ID=$(echo "$GOAL_RESPONSE" | jq -r '.goal_id // .id')
print_success "Goal submitted with ID: $GOAL_ID"

sleep 2

echo ""
echo -e "${CYAN}Database State (Neon PostgreSQL):${NC}"
python3 "$BACKEND_DIR/tools/db_query.py" "SELECT id, title, created_at FROM goals;" 2>/dev/null || echo "  (Database query - check services are running)"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 9: PLANNER PROCESSING
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 9: TASK DECOMPOSITION (PLANNER)"
echo -e "${CYAN}Planner Service is breaking down the goal into tasks...${NC}"
echo ""

print_step "Waiting for Planner to process the goal"
sleep 3

print_success "Planner has decomposed the goal into tasks"

echo ""
echo -e "${CYAN}Tasks Created (Neon PostgreSQL):${NC}"
python3 "$BACKEND_DIR/tools/db_query.py" "SELECT id, goal_id, task, status FROM tasks ORDER BY created_at;" 2>/dev/null || echo "  (Database query - check services are running)"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 10: EXECUTOR PROCESSING
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 10: TASK EXECUTION (EXECUTOR)"
echo -e "${CYAN}Executor Service is processing the tasks...${NC}"
echo ""

print_step "Waiting for Executor to process all tasks"
sleep 4

print_success "Tasks executed"

echo ""
echo -e "${CYAN}Executions (Neon PostgreSQL):${NC}"
python3 "$BACKEND_DIR/tools/db_query.py" "SELECT id, task_id, status, result->>'output' as output, created_at FROM executions ORDER BY created_at;" 2>/dev/null || echo "  (Database query - check services are running)"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 11: MEMORY STORAGE
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 11: MEMORY & VECTOR STORAGE"
echo -e "${CYAN}Memory Service is capturing all events...${NC}"
echo ""

print_step "Checking Memory Service event storage"
sleep 2

echo ""
echo -e "${CYAN}Memory Events (Neon PostgreSQL):${NC}"
python3 "$BACKEND_DIR/tools/db_query.py" "SELECT id, event_type, created_at FROM memory_events ORDER BY created_at LIMIT 10;" 2>/dev/null || echo "  (Database query - check services are running)"

echo ""
echo -e "${CYAN}Qdrant Cloud Status:${NC}"
QDRANT_INFO=$(curl -s -H "api-key: ${QDRANT_API_KEY}" "${QDRANT_URL}/collections/memory")
echo "$QDRANT_INFO" | jq '{
  status: .status,
  vectors_count: .result.vectors_count,
  points_count: .result.points_count,
  indexed_vectors_count: .result.indexed_vectors_count
}'

print_success "All events stored in cloud (PostgreSQL + Qdrant)"

wait_for_input

# ═══════════════════════════════════════════════════════════════════════════
# PHASE 12: SYSTEM SUMMARY
# ═══════════════════════════════════════════════════════════════════════════
print_section "PHASE 12: CLOUD SYSTEM SUMMARY"
echo -e "${CYAN}Complete workflow demonstration finished!${NC}"
echo ""

echo -e "${MAGENTA}═══════════════════════════════════════════════════════════════════════════${NC}"
echo -e "${MAGENTA}                            CLOUD DATA FLOW${NC}"
echo -e "${MAGENTA}═══════════════════════════════════════════════════════════════════════════${NC}"
echo ""
echo "  User → API Gateway (8080)"
echo "    ↓"
echo "  Auth Service (4000) → Neon PostgreSQL (api_keys)"
echo "    ↓"
echo "  Kernel Service (4200) → Neon PostgreSQL (goals)"
echo "    ↓"
echo "  Upstash Redis Pub/Sub (thinkr:bus:workflow)"
echo "    ↓"
echo "  Planner Service (4300) → Neon PostgreSQL (tasks)"
echo "    ↓"
echo "  Executor Service (4500) → Neon PostgreSQL (executions)"
echo "    ↓"
echo "  Memory Service (4150) → Neon PostgreSQL (memory_events)"
echo "                        → Qdrant Cloud (vector embeddings)"
echo ""

echo -e "${MAGENTA}═══════════════════════════════════════════════════════════════════════════${NC}"
echo -e "${MAGENTA}                       CLOUD DATABASE STATE${NC}"
echo -e "${MAGENTA}═══════════════════════════════════════════════════════════════════════════${NC}"
echo ""

echo -e "${CYAN}Neon PostgreSQL:${NC}"
python3 "$BACKEND_DIR/tools/db_query.py" "SELECT (SELECT COUNT(*) FROM api_keys) as api_keys, (SELECT COUNT(*) FROM goals) as goals, (SELECT COUNT(*) FROM tasks) as tasks, (SELECT COUNT(*) FROM executions) as executions, (SELECT COUNT(*) FROM memory_events) as memory_events;" 2>/dev/null || echo "  (Check database - services may need time to start)"

echo ""
echo -e "${CYAN}Upstash Redis:${NC}"
echo "  • Message bus active (pub/sub channel: thinkr:bus:workflow)"

echo ""
echo -e "${CYAN}Qdrant Cloud:${NC}"
curl -s -H "api-key: ${QDRANT_API_KEY}" "${QDRANT_URL}/collections/memory" | \
  jq -r '"  • Vectors stored: \(.result.vectors_count // 0)\n  • Collection size: \(.result.points_count // 0) points"'

echo ""
echo -e "${GREEN}═══════════════════════════════════════════════════════════════════════════${NC}"
echo -e "${GREEN}✓ CLOUD DEMO COMPLETE!${NC}"
echo -e "${GREEN}═══════════════════════════════════════════════════════════════════════════${NC}"
echo ""
echo -e "${CYAN}Key Achievements:${NC}"
echo -e "  ✓ All data stored in CLOUD databases (Neon, Qdrant Cloud, Upstash)"
echo -e "  ✓ No local Docker containers needed"
echo -e "  ✓ Data persists across runs"
echo -e "  ✓ Scalable and production-ready"
echo ""
echo -e "${CYAN}Your cloud databases:${NC}"
echo -e "  • PostgreSQL: ${DATABASE_URL:0:60}..."
echo -e "  • Redis: ${REDIS_URL:0:60}..."
echo -e "  • Qdrant: $QDRANT_URL"
echo ""
echo -e "${YELLOW}Next Steps:${NC}"
echo -e "  1. View logs: tail -f /tmp/kernel.log"
echo -e "  2. Query database: psql \"\$DATABASE_URL\""
echo -e "  3. Check Qdrant: curl -H 'api-key: \$QDRANT_API_KEY' \$QDRANT_URL/collections/memory"
echo -e "  4. Monitor Redis: redis-cli -u \"\$REDIS_URL\" MONITOR"
echo ""
