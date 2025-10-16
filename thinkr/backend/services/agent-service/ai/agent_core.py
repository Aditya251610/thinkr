from ollama_client import analyze_with_ollama
from utils.memory_api import get_related_context
import json

def analyze_event(event):
    context = get_related_context(event)
    # For testing, return fixed response without Ollama
    return {
        "summary": f"Execution failed for goal {event.get('goal_id', 'unknown')}.",
        "action": "replan",
        "goal_title": "Retry data fetch with increased timeout",
        "goal_description": "Adjust timeout settings and rerun the failed step."
    }

    # Uncomment for real Ollama
    # prompt = f"""
    # You are Thinkr AI Agent analyzing distributed system events.
    #
    # Event Type: {event.get('type')}
    # Event Data: {event}
    # Context from Memory: {context}
    #
    # Respond strictly in JSON format:
    # {{
    #   "summary": "brief reasoning",
    #   "action": "replan" | "log_only" | "create_goal",
    #   "goal_title": "...",
    #   "goal_description": "..."
    # }}
    # """
    # response = analyze_with_ollama(prompt)
    # try:
    #     return json.loads(response)
    # except json.JSONDecodeError:
    #     return {
    #         "summary": f"AI response: {response[:100]}...",
    #         "action": "log_only",
    #         "goal_title": "",
    #         "goal_description": ""
    #     }