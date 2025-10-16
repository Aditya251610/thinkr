import requests
import os

MEMORY_URL = os.getenv("MEMORY_URL", "http://localhost:4150")

def get_related_context(event):
    goal_id = event.get("goal_id")
    if not goal_id:
        return []
    try:
        r = requests.get(f"{MEMORY_URL}/recall?goal_id={goal_id}")
        return r.json().get("context", [])
    except Exception:
        return []