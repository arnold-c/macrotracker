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
credential and model. Only redacted metadata is returned to the browser.

To supply **one provider token** on every restart without writing its
value to disk, use Proton Pass CLI's `run` command. Create
`.env/server.env` with a *reference*, not a secret (vault identifier and
field name must match the item):

```dotenv
TRACKER_AI_PROVIDER=openrouter
TRACKER_AI_API_KEY=pass://<vault-share-id>/<item-id>/<field-name>
TRACKER_AI_MODEL=deepseek/deepseek-v4.1-flash
```

Then launch from outside the coding agent with `cargo run-web`.
The alias builds the UI/server and re-executes the server via
`pass-cli run --env-file .env/server.env` after compilation; secrets
are not available to Cargo build scripts. The injected token appears
in Settings as the active credential. Changing
its model or selecting another in-memory credential does not persist
unless an encrypted vault is configured. Do not use `pass-cli inject
--out-file` for this: it would write a plaintext secret to disk.

To persist **multiple credentials entered through Settings** and their
active selection, set `TRACKER_AI_VAULT_KEY` to a *separate*, randomly
generated 64-character hex value (32 bytes) when starting the server.
The server uses the `age` Rust crate to write an age passphrase-encrypted
file at `./.env/ai-keys.age` (relative to the server working directory).
`TRACKER_AI_VAULT_PATH` overrides this. The directory is created on
first save. An existing age file without its key (or with the wrong key)
stops startup rather than silently ignoring it. The file is not included
in JSON or CSV backups; back it up together with its separate key for
recovery. Pre-existing ephemeral credentials must be entered once more
after enabling the vault.

The Proton Pass item containing an API token is **not** suitable as
the vault encryption key: the latter must be separate and survive token
rotation. With a vault configured, credentials come from the vault;
`TRACKER_AI_API_KEY` is only read in the no-vault mode. On first startup
with the same key, an old `env/ai-keys.ai-vault` or
`.env/ai-keys.ai-vault` AES-GCM vault is automatically decrypted,
written in age format under `.env/`, verified, and then removed. If a
custom old `.ai-vault` path was configured, keep that
`TRACKER_AI_VAULT_PATH` for migration; the `.age` file is created beside
it. Do not change or lose the master key during migration.

Neither encrypted files nor process environment variables isolate
secrets from an agent with the same OS user or access to the running
server; that requires a separate process/user boundary. Model-driven
tool calls, image input and schema-enforced provider responses remain
future work.
