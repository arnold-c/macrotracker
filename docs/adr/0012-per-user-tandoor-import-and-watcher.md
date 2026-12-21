# Per-user Tandoor import with reviewed change updates

Status: accepted. Plan: `plan-tandoor.md`. Usage: `docs/tandoor.md`.

## Purpose

Behavioral change: let each user import recipes from their own Tandoor
instance and learn when linked recipes change there, without duplicating
recipe entry or bypassing review.

## Decision

Each user may configure one Tandoor connection (base URL and read-scoped
API token). Tokens are encrypted in the server vault, keyed by user, and
excluded from exports, backups and browser responses. A dedicated client
fetches only from the configured host over HTTPS without redirects. The
configured host must resolve to public addresses unless an administrator
allowlists that hostname for private resolution. The policy protects the
instance's network from its own non-admin users, who could otherwise use
the server for blind internal probing, GET side effects or cloud metadata
access. It is not a control on administrators, who already run the host.

Tandoor recipes are mapped deterministically from the REST API into the
existing recipe-import proposal and reviewed before saving. No AI is used.
Ingredients keep Tandoor's recorded amount and unit; the tracker's portion
matching and explicit serving-size lookup perform conversions. Tandoor's
own unit conversions are not used, and no mass is guessed.

A saved import keeps a link to the Tandoor recipe and a fingerprint of its
nutrition-relevant fields. An optional, per-user watcher (off by default)
only reports changed or removed linked recipes. A manual pull stores new
versions as pending updates; the current recipe remains in use until the
user approves each update in the recipe editor. Approval uses the existing
recipe-update history choice, chosen at pull time and editable in review,
defaulting to preserving diary snapshots. Dismissal acknowledges a version
without changing the recipe. Local recipes are never deleted because a
Tandoor recipe was removed.

This follows ADR 0006's per-result confirmation rule; unlike ADR 0008 there
is no batch-authorized save.

## Consequences

- The server makes outbound requests to user-configured hosts; the address
  policy and response limits bound that exposure.
- Users with split-horizon DNS need an administrator allowlist entry.
- Instructions, images and other non-nutrition Tandoor edits do not raise
  warnings.
- Links do not survive cross-account import or sharing.

## Implementation amendment

- Tokens are sealed with AES-256-GCM in the database, under a key derived
  from `TRACKER_AI_VAULT_KEY` with the user ID as authenticated data, rather
  than written to the AI vault file. Without the key the feature is
  unavailable.
- The private-host allowlist is edited by administrators in
  Administration → Tandoor and stored as instance data (exact host names).
  The operator-set `TRACKER_TANDOOR_PRIVATE_HOSTS` is also honoured and shown
  read-only.
- Links and pending updates are instance-only for now: they are not in
  personal exports or same-owner backups, and reset removes them with the
  linked recipes. Including them in same-owner backups remains planned.
