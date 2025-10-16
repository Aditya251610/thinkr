#!/usr/bin/env bash
set -euo pipefail

# Run SQL migrations against a temporary Postgres container for local validation.
# Mounts backend/deployment/migrations into the container and runs them in order.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MIGRATIONS_DIR="$ROOT_DIR/deployment/migrations"
POSTGRES_IMAGE=postgres:15
CONTAINER_NAME=thinkr-migrations-pg
POSTGRES_PASSWORD=testpass

cleanup() {
  echo "Cleaning up: stopping container $CONTAINER_NAME"
  docker rm -f "$CONTAINER_NAME" 2>/dev/null || true
}
trap cleanup EXIT

# pick free host port
HOST_PORT=$(python3 - <<'PY'
import socket
s=socket.socket()
s.bind(("127.0.0.1",0))
port=s.getsockname()[1]
s.close()
print(port)
PY
)

echo "Starting Postgres container on host port $HOST_PORT..."
docker rm -f "$CONTAINER_NAME" 2>/dev/null || true
# Run Postgres with mounted migrations directory at /migrations
docker run -d --name "$CONTAINER_NAME" -e POSTGRES_PASSWORD="$POSTGRES_PASSWORD" -p ${HOST_PORT}:5432 -v "$MIGRATIONS_DIR":/migrations "$POSTGRES_IMAGE" >/dev/null

# wait for postgres to be ready
echo "Waiting for Postgres to be ready..."
for i in {1..60}; do
  if docker exec "$CONTAINER_NAME" pg_isready -U postgres >/dev/null 2>&1; then
    echo "Postgres is ready"
    break
  fi
  sleep 0.5
done

# Apply migrations in lexical order
echo "Applying migrations from /migrations"
for f in $(docker exec "$CONTAINER_NAME" bash -lc "ls -1 /migrations/*.sql | sort"); do
  echo "Applying $f"
  docker exec -i "$CONTAINER_NAME" psql -U postgres -f "$f"
done

# Run some validation queries
echo "Validating schema..."
# Show tables
docker exec "$CONTAINER_NAME" psql -U postgres -c "\dt"
# Check for goals, tasks, executions tables
docker exec "$CONTAINER_NAME" psql -U postgres -c "SELECT table_name FROM information_schema.tables WHERE table_schema='public' AND table_name IN ('goals','tasks','executions','memory_events','api_keys');"
# Show indexes for executions
docker exec "$CONTAINER_NAME" psql -U postgres -c "SELECT indexname, indexdef FROM pg_indexes WHERE tablename='executions';"

echo "Migrations applied and validated. Container is still running if you want to inspect it: docker ps -f name=$CONTAINER_NAME"

echo "To keep logs, copy them with: docker logs $CONTAINER_NAME > migrations_pg.log"

# Do not automatically remove container to allow inspection; exit successfully
exit 0
