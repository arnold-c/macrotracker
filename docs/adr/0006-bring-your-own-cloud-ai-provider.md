# AI features use a user-supplied cloud provider key

AI describe, label scan and recipe import call a cloud LLM chosen in
settings: OpenAI, Anthropic, Gemini or OpenRouter, using the user's own
API key entered over HTTPS and held on the server (never returned to the
client after submission). The server talks to them through one internal `AiProvider` interface with
three adapters — OpenAI-compatible (covers OpenAI and OpenRouter),
Anthropic, and Gemini — each supporting tool calls, image input and
JSON-schema output. The LLM never writes to the database directly: it
calls read-only tools (`search_foods`, `get_portions`) and returns
proposals the user confirms. Local models were considered and deferred.

The initial text-describe implementation supports these four providers
with server-side catalogue matching after the model splits the text.
Settings accepts multiple credentials per provider and selects one
credential and model. For now credentials and selection are process-local
and lost on restart; only redacted metadata is returned to the browser.
Persistent encrypted storage, model-driven tool calls, image input and
schema-enforced provider responses remain future work.
