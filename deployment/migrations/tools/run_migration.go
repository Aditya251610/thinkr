package main

import (
    "database/sql"
    "flag"
    "fmt"
    _ "github.com/lib/pq"
    "io/ioutil"
    "log"
)

func main() {
    var dsn string
    var file string
    flag.StringVar(&dsn, "database-url", "", "Postgres connection string")
    flag.StringVar(&file, "file", "", "SQL file to run")
    flag.Parse()
    if dsn == "" || file == "" {
        log.Fatalf("--database-url and --file are required")
    }
    b, err := ioutil.ReadFile(file)
    if err != nil {
        log.Fatalf("read file: %v", err)
    }
    db, err := sql.Open("postgres", dsn)
    if err != nil {
        log.Fatalf("open db: %v", err)
    }
    defer db.Close()
    sqls := string(b)
    fmt.Printf("Executing %s on %s\n", file, dsn)
    if _, err := db.Exec(sqls); err != nil {
        log.Fatalf("exec: %v", err)
    }
    fmt.Println("Done")
}
