# Deployment helper: local DB migrations and run instructions

This folder contains minimal SQL migrations and quick run commands to boot a local Postgres and run services for development.

Prerequisites
- Docker (for local Postgres) or a running Postgres instance
- Rust toolchain and `cargo` to build/run services

1) Start a local Postgres (simple Docker example)

```bash
# runs Postgres on 5432 with database/user `thinkr` and password `pass`
docker run --name thinkr-postgres -e POSTGRES_PASSWORD=pass -e POSTGRES_USER=thinkr -e POSTGRES_DB=thinkr -p 5432:5432 -d postgres:15
```

2) Apply SQL migrations

From the repository root (this workspace) you can apply each SQL file into the running `thinkr-postgres` container:

```bash
# apply api_keys migration
cat thinkr/backend/deployment/migrations/001_create_api_keys.sql | docker exec -i thinkr-postgres psql -U thinkr -d thinkr

# apply memory_events migration
cat thinkr/backend/deployment/migrations/002_create_memory_events.sql | docker exec -i thinkr-postgres psql -U thinkr -d thinkr
```

If you use a local psql client instead, run:

```bash
psql "postgres://thinkr:pass@127.0.0.1:5432/thinkr" -f thinkr/backend/deployment/migrations/001_create_api_keys.sql
psql "postgres://thinkr:pass@127.0.0.1:5432/thinkr" -f thinkr/backend/deployment/migrations/002_create_memory_events.sql
```

3) Environment variables
- `DATABASE_URL` — Postgres connection string used by services. Example:

```bash
export DATABASE_URL="postgres://thinkr:pass@127.0.0.1:5432/thinkr"
```

- Per-service defaults (examples):
  - auth-service: PORT=4000
  - executor-service: PORT=4200
  - planner-service: PORT=4300
  - kernel-service: PORT=4400
  - agent-service: PORT=4500
  - monitor-service: PORT=4600
  - memory-service: PORT=4700
  - reasoner-service: PORT=4800
  - api-gateway: PORT=8080

4) Run a single service (examples)

```bash
# build and run memory-service using the local DB
cd thinkr/backend
export DATABASE_URL="postgres://thinkr:pass@127.0.0.1:5432/thinkr"
PORT=4700 cargo run -p memory-service

# or run the built binary in background
PORT=4700 DATABASE_URL="$DATABASE_URL" nohup target/debug/memory-service &>/tmp/memory.log &
```

5) Quick sanity checks

```bash
# generate an API key (auth service)
curl -sS -X POST -H "Content-Type: application/json" -d '{"user_id":"dev","limit":1000}' http://127.0.0.1:4000/auth/generate | jq .

# validate a key
curl -sS -X POST -H "Content-Type: application/json" -d '{"key":"<API_KEY>"}' http://127.0.0.1:4000/auth/validate | jq .

# plan -> memory (via gateway, using x-api-key header)
curl -sS -X POST -H "Content-Type: application/json" -H "x-api-key: <API_KEY>" -d '{"goal_id":"g1","title":"demo","description":"desc"}' http://127.0.0.1:8080/svc/planner/plan

# check memory
curl -sS -H "x-api-key: <API_KEY>" http://127.0.0.1:8080/svc/memory/events/latest | jq .
```

6) Notes
- The migrations are intentionally minimal. In CI/production use a proper migration tool (e.g., Flyway, Diesel migrations, or sqlx migrate).
- The example credentials above are for local dev only. Use secure credentials and secrets management for staging/production.
