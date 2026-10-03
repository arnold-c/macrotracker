# MacroFactor import review

The authenticated preview endpoint accepts multipart `workbook` (.xlsx),
`food_log` (.csv), and optional IANA `zone`. Preview creates no personal
records. Food, weight and Library rows remain editable and confirmation
revalidates them before writing.

## Workbook upload retention

Preview JSON contains `workbook_id: string | null`, not workbook bytes.
Confirmation sends that ID with the reviewed rows to the existing
`/api/v1/import/macrofactor/confirm` endpoint. The ID is restricted to the
verified owner and database; knowing another owner’s ID grants no access.
Raw `workbook` JSON is no longer accepted. This is an intentional contract
change; clients must request a fresh preview with the updated contract.

Uploads are retained in server memory for 30 minutes, with at most two
retained workbooks per owner/database, 64 workbooks globally and 128 MiB globally. Individual
workbooks remain limited to 32 MiB and request-body limits still apply.
Expired uploads are pruned when storage is accessed. Restart discards all
uploads; expired/missing previews must be uploaded again. This ephemeral
upload retention is distinct from durable Library import/repair staging.

A confirmation lease rejects overlapping confirmations of the same upload.
The upload remains available until its original expiry for correction/retry;
confirmation does not extend expiry. Sequential repeated confirmations use
existing import identity and tombstone rules, rather than resurrecting or
replacing previously imported records. Edited values are always revalidated.
A confirmation already running may finish after expiry.

Category commits remain independent, not whole-import atomic. A later failure
can leave earlier categories committed; retry uses their existing duplicate
rules. Dated weight/diary evidence is saved before the undated goal is bound.
Workbook Library rows retain their exported nutrition and normal durable
repair/background reconstruction policy (ADR 0008).
