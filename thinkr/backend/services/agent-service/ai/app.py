from fastapi import FastAPI, Request
from agent_core import analyze_event
from ollama_client import analyze_with_ollama
import json

app = FastAPI()

@app.post("/ai/analyze")
async def analyze(request: Request):
    event = await request.json()
    result = analyze_event(event)
    return result

@app.post("/ai/chat")
async def chat(request: Request):
    data = await request.json()
    user_prompt = data.get("query")
    response = analyze_with_ollama(f"Convert this into a Thinkr goal JSON: {user_prompt}")
    try:
        return json.loads(response)
    except:
        return {"generated_goal": response}

@app.get("/ai/recall")
async def recall(goal_id: str):
    from utils.memory_api import get_related_context
    event = {"goal_id": goal_id}
    context = get_related_context(event)
    return {"context": context}

@app.post("/ai/replan")
async def replan(request: Request):
    data = await request.json()
    # Logic to trigger new goals, perhaps publish to Redis or something
    # For now, just analyze
    result = analyze_event(data)
    return result