# Backend Scripts

This directory contains all scripts for the Thinkr backend system.

## Directory Structure

```
scripts/
├── demo/          # Demo scripts for showcasing the system
│   ├── demo.sh            # Local demo with Docker
│   └── demo_cloud.sh      # Cloud demo with Neon, Upstash, Qdrant
├── test/          # Test and validation scripts
│   ├── test_workflow.sh        # Workflow testing
│   ├── production_e2e_test.sh  # End-to-end testing
│   └── start_and_test.sh       # Quick start and test
└── utils/         # Utility and helper scripts
    ├── redis_poc.sh            # Redis proof of concept
    ├── redis_integration_test.sh
    ├── apply_migrations.sh
    └── run_migrations.sh
```

## Usage

### Running Demos

**Local Demo (with Docker):**
```bash
cd /workspaces/thinkr/thinkr/backend
./scripts/demo/demo.sh
```

**Cloud Demo (with Neon, Upstash, Qdrant):**
```bash
cd /workspaces/thinkr/thinkr/backend
./scripts/demo/demo_cloud.sh
```

### Running Tests

```bash
cd /workspaces/thinkr/thinkr/backend
./scripts/test/test_workflow.sh
```

### Database Queries

Use the db_query tool located in `tools/`:
```bash
python3 tools/db_query.py "SELECT * FROM goals;"
```

## Configuration

Environment files are located in `config/`:
- `config/.env.production` - Production cloud credentials
- `config/templates/.env.production.template` - Template for production config
