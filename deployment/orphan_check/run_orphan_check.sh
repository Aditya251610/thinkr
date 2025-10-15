#!/usr/bin/env bash
set -euo pipefail

if [[ -z "${DATABASE_URL:-}" ]]; then
  echo "Please set DATABASE_URL environment variable (Postgres connection string)"
  exit 2
fi

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
echo "Building orphan_check utility..."
pushd "$HERE" >/dev/null
go build -o orphan_check ./orphan_check.go
./orphan_check --database-url="$DATABASE_URL"
popd >/dev/null
