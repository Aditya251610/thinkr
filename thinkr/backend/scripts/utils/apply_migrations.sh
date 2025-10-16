#!/usr/bin/env bash
set -euo pipefail

# Apply SQL migration files (deployment/migrations/*.sql) to a provided Postgres DATABASE_URL.
# Usage:
#   DATABASE_URL="postgres://user:pass@host:port/dbname?sslmode=require" ./apply_migrations.sh
# or
#   ./apply_migrations.sh "postgres://user:pass@host:port/dbname?sslmode=require"

MIGRATIONS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/deployment/migrations"

if [[ $# -ge 1 ]]; then
  DATABASE_URL="$1"
elif [[ -n "${DATABASE_URL:-}" ]]; then
  : # use env
else
  echo "ERROR: DATABASE_URL must be provided as env or first arg"
  echo "Usage: DATABASE_URL=\"postgres://user:pass@host:port/dbname?sslmode=require\" $0"
  exit 2
fi

echo "Using DATABASE_URL: ${DATABASE_URL%%@*}@*** (host masked)"

# psql accepts a DATABASE_URL; run migrations in lexical order
for f in "$(ls "$MIGRATIONS_DIR"/*.sql | sort)"; do
  echo "Applying $f"
  psql "$DATABASE_URL" -f "$f"
done

echo "All migrations applied to database (as provided by DATABASE_URL)."
