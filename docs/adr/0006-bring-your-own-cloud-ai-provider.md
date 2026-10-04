# AI features use a user-supplied cloud provider key

AI describe, label scan and recipe import call a cloud LLM chosen in
settings: OpenAI, Anthropic, Gemini or OpenRouter, using the user's own
API key entered over HTTPS and held on the server (never returned to the
client after submission). The server talks to them through one internal `AiProvider` interface with
three adapters — OpenAI-compatible (covers OpenAI and OpenRouter),
Anthropic, and Gemini — each supporting tool calls, image input and
JSON-schema output. The LLM never writes to the database directly: it
calls read-only tools (`search_foods`, `get_portions`) and returns
proposals the user confirms. Batch workbook reconstruction is an explicit
exception: one batch authorization permits asynchronous ingredient saving,
with later Library staging review and exported nutrition preserved (ADR
[0008](0008-background-workbook-library-reconstruction.md)). Local models
were considered and deferred.

## Administration and session authorization (implementation amendment)

AI credentials, model routing and diagnostic payload logs are instance-wide
administrative capabilities. Managing credentials/routing, enabling or
browsing payload logs, and downloading their contents require a verified
session for an enabled administrator account. Trusted-network access or the
bootstrap owner ID alone grants no request identity or administrative access.
Ordinary users may use the configured AI features and review redacted attempt
reports, but cannot manage keys or read diagnostic payload logs. Personal
Settings and Administration are separate navigation areas; references to AI
settings below mean **Administration → AI**. This supersedes the original
single-user trusted-network administration assumption, not provider behavior.
See [authentication](../authentication.md) for account/session policy.

The initial text-describe implementation supports these four providers
with server-side catalogue matching after the model splits the text.
Settings accepts multiple credentials per provider. The active credential
and model remain the default; optional task assignments select a provider
and freely entered model ID for nutrition-label parsing, food classification,
text describe, recipe web pages and cookbook photos. Assignments contain
no token ID and can be saved before credentials are available. At request
time, use the active, unexpired credential if it matches the provider;
otherwise use the newest unexpired credential for that provider. Do not
silently use another provider's token. Routing uses stable
task names (`label_scan`, `food_classifier`, `describe`, `recipe_url`,
`recipe_photo`), so new features can reuse the same request pipeline.
Only redacted metadata and model selections are returned to the browser.

Food classification is opt-in and can use OpenAI, Anthropic, Gemini or
OpenRouter with an exact user-supplied model ID. Manual search offers an
explicit “Suggest best match with AI” action, rather than paid calls on
every keystroke. It recommends one of the visible, enabled-source foods.
Describe first uses its text-parsing model to split the description into
food items and amounts. Each item is then searched in the food database;
the independent decision classifier receives that item's catalogue options,
chooses the best option, and places it first in the review proposals.
Empty candidate lists skip classification rather than inventing a food.
Up to three item decisions run concurrently, keeping input order and
limiting provider load rather than summing every item's latency.
The classifier receives compact candidate names, sources, brands, portions,
basic nutrition (energy, fat, carbohydrate, protein and sodium, rounded to two
decimal places) and the user's last diary-use timestamp. Full micronutrient
profiles and previous quantities are not needed for identity selection and
are omitted. Stored nutrition and described quantities are unchanged.
It may abstain and cannot invent food IDs or write diary entries. If
classification fails, ordinary search and describe candidates remain
usable. Described quantities take precedence over diary amount memory.

An optional shared fallback provider/model is tried once after a
provider failure, malformed JSON or a domain-invalid proposal. A primary
without an available credential can also use the fallback. Successful primary calls
and invalid client input do not trigger another call. The fallback can
use a different provider; users must choose an image-capable model if it
is to cover label and cookbook photos. Both attempts can incur charges.
Task assignments and fallback are stored in the encrypted vault when
configured, otherwise held in memory, but are not tied to any credential.
Removing or rotating tokens leaves those models unchanged. Older vaults
without routing preserve their existing active selection. Older task
assignments that referenced a token ID migrate to that token's provider
while preserving the model; subsequent saves omit token IDs. Legacy
references to missing tokens stop startup rather than guessing a provider.

## Web-backed serving-size lookup

`serving_lookup` is a separate opt-in task, not `recipe_url`. Assign an
OpenRouter generative model in Administration → AI, reusing an existing token.
Unlike ordinary requests, this task explicitly enables the
[web plugin](https://openrouter.ai/docs/guides/features/plugins/web-search)
with `engine: exa` and at most three results. No separate search key or
`:online` model suffix is required; search and model calls incur charges.
Direct OpenAI, Anthropic and Gemini search adapters are not implemented
for this task, and decision-only Jev is incompatible. Such selections,
including unsupported shared fallbacks, fail explicitly without sending
an ordinary completion and pretending it browsed. Removing the task
assignment disables lookup, rather than using the unrelated active parser.

The server sends only the selected food's name/brand and requested measure,
not the whole recipe or diary. Web results are untrusted data, not commands.
The model extracts a source serving's grams and volume, exact URL, verbatim
quote and measurement explanation. Its URL/quote must match provider-returned
`url_citation` evidence, including the source excerpt; model-supplied citation
lists are overwritten. Missing excerpts or implausible densities fail validation
and may trigger the single shared fallback. Evidence abstention is a successful
no-result response and does not trigger a paid fallback or create a food.
Excerpt matching is not independent verification of the model's interpretation.

The app deterministically scales that density to its metric tsp (5 mL), tbsp
(15 mL), cup (250 mL) or mL. The model must identify the source's measurement
convention rather than silently treating US cups as metric. Other measures
remain manual. **Find equivalent and create copy** is explicit user authorization
for one lookup and one custom-food creation; no model has database write access.
The custom-food API saves the unchanged source nutrition and new portions.
The ingredient uses the entered measure, not the prior default portion's mass.
An unsuccessful post-save detail fetch retains the created ID for retry without
duplicating foods. Catalogue foods and their barcodes are never modified.

The original equivalence, URL, quote and caveats live in `foods.portion_reference`,
separate from current portions. Library and custom-food editing show this
read-only reference; backups include it and older backups default to NULL.
**Adjust serving conversion** edits the copy without changing per-100 g nutrition,
original evidence or historical diary snapshots. This is an estimate until the
user measures their own food, not a guarantee of ingredient density.

## Jev catalogue decisions

Jev is a typed decision model, **not a chat-completions model**. For the
OpenRouter food classifier, use `typesafe/jev-1.13` or the latest alias
`~typesafe/jev-latest` (including the leading `~`). The unprefixed
`typesafe/jev-latest` is not a valid alias. Model IDs remain freely entered;
Settings warns about this known spelling mistake without silently rewriting
saved configuration.

The adapter sends Jev requests to
`POST https://openrouter.ai/api/alpha/decisions`, with one item's query and
catalogue context in `state`, and one `choice` question in
`questions.selection`. Criteria reference the supplied catalogue options
using short local labels, plus an explicit `none` option. Responses must have
`answers.selection.type = "choice"` and an allowed choice label. The server
maps that label back to the original catalogue ID; it never accepts an
invented food ID. Confidence/probabilities are retained in optional payload
logs, not interpreted as a calibrated guarantee for this application. All
choices still require review. The alpha API may evolve; verify against the
[Decisions reference](https://openrouter.ai/docs/api/api-reference/alphadecisions/submit-a-decisions-questions-and-answers-request)
and [Jev hub](https://openrouter.ai/docs/guides/community/jev) when changing it.

Generative classifiers on all four supported providers answer the same
option-selection question as JSON containing `choice`. The existing shared
fallback can switch between typed Jev and generative models without bypassing
validation. `none` is successful abstention and does not trigger a paid
fallback. Jev cannot generate parsed food lists or extract images; assigning
it to those tasks fails before sending a request, and may use an explicitly
configured compatible fallback instead.

Describe instructions require non-empty units and show a counted-food/slice
example. A count with no stated size uses `piece`, not an invented egg size;
explicit weights and household units are preserved. Missing/blank units are
rejected, never silently filled with `serving` or inferred from food names.
A rejected response can still incur charges and cause one fallback call.

Describe items also return a verbatim `source_text` excerpt, validated against
input and displayed beside the selected food. For simple comma-, semicolon-
or newline-separated mass lists, source entries must cover the list exactly
in order; missing, truncated or duplicated entries reject the proposal and
can trigger fallback. Explicit leading g/kg/oz/lb amounts (including `150g`)
are read and converted to grams locally, taking precedence over model-returned
amounts such as `1 piece`. This is deliberately not a general natural-language
quantity parser: counted/household measures and complex prose still rely on
model parsing and user review. No density or household weight is guessed.
Recipe handoff and saving retain that source text and any explicit source mass
separately from editable ingredient amounts, using existing recipe provenance.

## Diagnosing AI requests

Describe review shows text-parsing attempts and a separate decision report
for every food. Reports distinguish a classifier-selected match from ordinary
catalogue ranking, abstention, disabled classification, missing credentials
and failed requests. Each actual attempt includes provider, requested model,
provider-reported model/request ID when available, redacted credential ID,
HTTP status, elapsed time, API mode (generative or typed Decisions), fallback
use and whether a custom endpoint was used. Domain rejections include static
validation codes such as `empty_unit`, so an HTTP 200 response is not confused
with a usable proposal. Text-parsing failures return those reports even when
there are no proposals; the browser retains the description for retry. Metadata-only start/end records also go to server stderr for all tasks.
No prompts, responses or secret values are included in those metadata records.
A credential's last-used timestamp records an attempt, not success.

To temporarily inspect **request and response payloads for every AI task**,
use **Administration → AI → AI debug logging → Enable detailed AI payload logging**.
The server-wide toggle applies immediately without a restart. It is deliberately
held in memory, separate from credentials and database preferences: logging is
always off after a restart, even if `TRACKER_AI_DEBUG_LOG` is set. Only an
enabled administrator's verified session can control it or browse/download
payload logs, as with AI credentials. Ordinary users cannot access these
administrative endpoints.

The default base path is `.env/ai-debug.jsonl`. The optional non-secret launch
setting `TRACKER_AI_DEBUG_LOG` overrides that base path; it **no longer enables
logging**. Each UTC date gets a separate file, for example
`.env/ai-debug-2026-09-30.jsonl` for unscoped setup calls. Authenticated calls
use a separate hashed owner path, e.g.
`.env/ai-debug-user-<owner-hash>-2026-09-30.jsonl`. Ownership comes from verified
sessions or background-job ownership, including spawned classifier decisions.
Owner IDs are never interpolated directly into paths. Multiple sessions for
the same owner on a date append to that owner's file. Midnight switches files on the next write without resetting the session
expiry or byte budget. A call crossing midnight can have its request and
response in different daily files, correlated by the same `call_id`.

`GET /api/v1/ai/logging` reports the enabled state, expiry, today's filename and
any automatic stop reason. `PUT /api/v1/ai/logging` accepts only `{ "enabled":
true }` or `{ "enabled": false }`; the browser cannot select arbitrary paths.
Turning logging off closes the file and prevents subsequent responses/outcomes
from in-flight calls from being logged. Re-enabling creates a new session and
does not capture responses from the previous one. An idempotent enable does
not extend the current session's lifetime.

Reproduce the problem with logging enabled. The log is JSON Lines, with
`request` and `response` / `network_failure` events keyed by `call_id`, followed
by an `outcome` record for validation success/failure. For example, a response
with HTTP 200 followed by `outcome: "failed"`, `reason: "invalid_proposal"` and
`validation_error: "empty_unit"` explains why the fallback was attempted.
It includes the sent model messages and catalogue options, raw provider
responses including HTTP errors and rejected/malformed output, status and
timing. The on-page **Detailed log call ID** links an attempt to these records.
Skipped calls (disabled classifier or missing credentials) have no payload
log because no request was sent; their metadata report explains why.

**Food descriptions and history are sensitive.** The log excludes auth
headers, redacts the request credential's value in bodies, and omits image
base64 data (recording its size instead). Each body is capped at 256 KiB and
marked `truncated` if necessary. On Unix the log is mode 0600. Logging stops
one hour after enabling, at 10 MiB written during a session, or when a daily
file reaches 10 MiB, whichever comes first. Write failures also disable logging;
Settings reports expiry, limits and write failures. Existing files are retained,
never automatically deleted. Logs are not included in database backups; the
default `.env/` directory is ignored by version control. Turn the toggle off to
stop immediately, and delete sensitive files on the server when finished. A
full daily file must be removed or rotated manually before logging can resume
on that date. No detailed payload logging is enabled by default. Lightweight
attempt metadata still goes to stderr, independently of the payload toggle.

Last-use timestamps update immediately in memory. In vault mode, activity-only
saves are coalesced for 60 seconds and run on a blocking worker, avoiding an
age password-KDF encryption for every item. Configuration changes still save
immediately. A crash before an activity flush may lose the latest timestamp,
not a credential or model change.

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
tool calls and schema-enforced provider responses remain future work;
image input and server-side proposal validation are implemented.
