# Personal-data format and policy inventory

Structural inventory for simplification Phase 8. Public formats and policies
are unchanged. Do not turn their intentional differences into one generic
import operation.

## Responsibilities

| Module | Responsibility |
| --- | --- |
| `personal_data.rs` | Shared direct-owner classification, food children and explicit reset order; schema coverage tests |
| `personal_export.rs` | Owner-filtered consistent JSON snapshot, CSV archive from that snapshot, explicit RESET operation |
| `restore.rs` | Allowlisted table specs, natural-key/NULL matching, dependency remapping, conflict preview/revalidation, atomic original-owner recovery and compatibility upgrades |
| `restore/portable.rs` | Selective graph bundling, destination-scoped identities, cross-account owner rewrite, hidden dependencies, graph bounds/cycles and canonical program merge |
| `restore/program_history.rs` | Recovery-only legacy program compatibility |
| `maintenance.rs` | Publication-safe scheduled backup and fresh-database disaster recovery; never overwrite an existing destination |
| `import.rs` | MacroFactor review/confirmation only; no personal format or reset policy |

## Formats and identity

- `macro-tracker-user-backup-v1`: recovery snapshot, original owner retained.
- `macro-tracker-personal-data-v1`: portable export, destination always the
  authenticated owner. Either supported format can be selected for portable
  import; the original owner field never grants access to that account.
- Files written before the Macro Tracker rename carry the same contents under
  `fitness-tracker-user-backup-v1` and `fitness-tracker-personal-data-v1`;
  both are still accepted wherever the new tag is. Exports write the new tags.
- CSV archive: one table per file including headers for empty tables; derived
  from the same JSON snapshot, not a second ownership implementation.
- Export excludes credentials, sessions, roles, AI secrets and share/access
  bookkeeping. Referenced catalogue foods retain shared ownership in recovery
  exports; portable import copies required catalogue dependencies privately.

Recovery specs are parent-first and explicitly enumerate primary/natural keys:
weigh-ins use owner/timestamp/zone; goals use owner/start; saved targets use
owner/goal/week; foods use source/source-ID (NULL disables natural matching);
portions use food/name/grams; recipes use food; Library repair uses
owner/category/name; ingredients use recipe/position; diary import uses
owner/import-key (NULL disables matching). Composite primary keys cover
completeness, historical/reference targets, nutrient children and favourites.
Superseded/pending goal configurations retain their distinct NULL-date rules.
Portable copied IDs are deterministic destination/source/table/ID hashes,
not guesses from food names or barcodes.

## Dependencies and operation differences

Recovery retains tombstones and durable Library reconstruction rows. Portable
selection includes required foods, portions and nested recipes but excludes
deleted top-level records and background reconstruction queues. Diary-only
private dependencies remain hidden; existing visible Library items are not
hidden by an import. Original nutrient snapshots, recipe variants/provenance,
local dates/time zones, frozen priors and saved target references survive.

Recovery and portable import share the reviewed transactional merge engine:
identical rows skip; differing values/obsolete children require explicit
keep/replace; conflicts are revalidated under the write transaction. Foreign
IDs cannot disclose or attach to another owner's private graph. Recipe cycles
and excessive depth are rejected. Incompatible program histories are rejected
rather than silently resegmented. Portable program import requires canonical
superseded metadata; legacy repairs belong only to migration/recovery.
Supported additive defaults remain in recovery's explicit compatibility code.

Reset has a separate foreign-key-ordered SQL list, cascades personal children,
and preserves authentication and shared reference catalogue rows. It does not
use recovery insertion order in reverse as an inferred policy.

## Existing regression coverage

- `personal_data` schema classification and reset coverage;
  `restore` recovery-spec coverage.
- `personal_export_tests`: owner-scoped JSON/CSV, empty headers, reset preserving
  reference foods and other users.
- `restore_tests`: categories/dependencies, snapshots/variants/provenance,
  natural-key remapping, foreign IDs, legacy defaults and rollback.
- `restore/portable/tests`: category selection, cross-account identities,
  repeat import, cycles, obsolete children and incompatible timelines.
- `restore/portable/program_history_tests`: canonical-only imports, pending
  configurations, retained priors/targets and transactional rollback.
- Authentication tests: real-session isolation, credential/session exclusion,
  account authorization and administrative exports.
- Maintenance tests: fresh-database refusal, publication failure cleanup,
  disaster recovery without catalogue downloads or credentials.

Manual browser/scheduler and real-device acceptance remain separate from
these automated gates. See [personal data](personal-data.md),
[backups](backups.md), and [program-history repair](program-history-repair.md).
