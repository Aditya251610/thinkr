import requests

def analyze_with_ollama(prompt: str, model="phi3:3.8b"):
    response = requests.post(
        "http://localhost:11434/api/generate",
        json={"model": model, "prompt": prompt, "options": {"temperature": 0.2}}
    )
    return response.json().get("response", "")