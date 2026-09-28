# AI features use a user-supplied cloud provider key

AI describe, label scan and recipe import call a cloud LLM chosen in
settings: OpenAI, Anthropic, Gemini or OpenRouter, using the user's own
API key held in server configuration (never sent to the client). The
server talks to them through one internal `AiProvider` interface with
three adapters — OpenAI-compatible (covers OpenAI and OpenRouter),
Anthropic, and Gemini — each supporting tool calls, image input and
JSON-schema output. The LLM never writes to the database directly: it
calls read-only tools (`search_foods`, `get_portions`) and returns
proposals the user confirms. Local models were considered and deferred.
