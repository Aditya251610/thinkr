#!/usr/bin/env python3
"""
Helper script for querying PostgreSQL database in demo_cloud.sh
Usage: python3 db_query.py "SQL QUERY"
"""
import sys
import os
import psycopg2
from psycopg2.extras import RealDictCursor

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 db_query.py 'SQL QUERY'", file=sys.stderr)
        sys.exit(1)
    
    query = sys.argv[1]
    
    try:
        conn = psycopg2.connect(os.environ['DATABASE_URL'])
        cur = conn.cursor(cursor_factory=RealDictCursor)
        cur.execute(query)
        
        # Check if it's a SELECT query
        if query.strip().upper().startswith('SELECT') or query.strip().startswith('\\'):
            rows = cur.fetchall()
            if rows:
                # Print header
                headers = list(rows[0].keys())
                col_widths = [max(len(str(h)), max(len(str(row[h])) for row in rows)) for h in headers]
                
                # Print separator
                print(" | ".join(h.ljust(w) for h, w in zip(headers, col_widths)))
                print("-+-".join("-" * w for w in col_widths))
                
                # Print rows
                for row in rows:
                    print(" | ".join(str(row[h]).ljust(w) for h, w in zip(headers, col_widths)))
            else:
                print("(No rows)")
        else:
            conn.commit()
            print(f"Query executed successfully. Rows affected: {cur.rowcount}")
        
        cur.close()
        conn.close()
    except Exception as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)

if __name__ == "__main__":
    main()
