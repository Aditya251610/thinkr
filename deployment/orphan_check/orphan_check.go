package main

// Small utility to list orphaned goal_id references in tasks and executions
// Usage: go run orphan_check.go --database-url="$DATABASE_URL"

import (
    "database/sql"
    "flag"
    "fmt"
    _ "github.com/lib/pq"
    "log"
)

func main() {
    dsn := flag.String("database-url", "", "Postgres connection string")
    flag.Parse()
    if *dsn == "" {
        log.Fatal("--database-url is required")
    }
    db, err := sql.Open("postgres", *dsn)
    if err != nil {
        log.Fatalf("open db: %v", err)
    }
    defer db.Close()

    type Row struct{
        GoalID string
        Count int
    }

    queries := map[string]string{
        "executions": `SELECT executions.goal_id::text AS goal_id, count(*) FROM executions LEFT JOIN goals ON executions.goal_id = goals.id WHERE goals.id IS NULL GROUP BY executions.goal_id ORDER BY count DESC;`,
        "tasks": `SELECT tasks.goal_id::text AS goal_id, count(*) FROM tasks LEFT JOIN goals ON tasks.goal_id = goals.id WHERE goals.id IS NULL GROUP BY tasks.goal_id ORDER BY count DESC;`,
    }

    for tbl, q := range queries {
        fmt.Printf("\nOrphaned goal references in %s:\n", tbl)
        rows, err := db.Query(q)
        if err != nil {
            log.Fatalf("query %s: %v", tbl, err)
        }
        defer rows.Close()
        found := false
        for rows.Next() {
            var r Row
            if err := rows.Scan(&r.GoalID, &r.Count); err != nil {
                log.Fatalf("scan: %v", err)
            }
            fmt.Printf("  goal_id=%s count=%d\n", r.GoalID, r.Count)
            found = true
        }
        if !found {
            fmt.Println("  none")
        }
    }
}
