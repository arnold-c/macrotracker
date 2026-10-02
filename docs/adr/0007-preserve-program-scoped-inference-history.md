# 0007 — Preserve program-scoped inference history

## Status

Accepted.

## Context

Running inference only for the active goal hid all earlier estimates when
starting a new program. Superseded goals were soft-deleted even though
users still needed their history. A program reset should isolate future
inference, not remove prior reports.

## Decision

Programs form chronological, inclusive date intervals. Starting a new
program closes its predecessor the previous day. Closed programs remain
live historical records, with their confirmed priors intact. A migration
recovers goals soft-deleted by the old supersession mechanism.

Stored intervals are canonical, not repaired only at display time. Replace
legacy placeholder starts with the owner's earliest recorded coverage date.
If there is no dated evidence, retain a pending configuration with null dates
until its first recorded day. A same-day superseded version never occupied
an interval: retain its ID, priors and target references with `superseded=1`
and null dates, rather than create a backwards interval or silently delete it.
Unknown malformed/overlapping histories fail the transactional migration.
Database constraints and triggers guard every writer, including raw restore
and import paths. Original-owner recovery of legacy JSON retains the same
evidence-based repair; normal personal import requires canonical metadata
and never repairs program dates. Compatibility is confined to upgrade and
recovery modules. See [upgrade procedure](../program-history-repair.md).

Run the causal filter independently within each interval, then concatenate
its outputs for main reports. New program priors and observations cannot
change earlier interval outputs. An earlier raw measurement may initialise
the new tissue weight, but expenditure evidence is not carried across the
boundary. Historical diary/weight corrections can still recalculate the
interval they belong to; history is not an immutable cache of chart pixels.

An implicit maintenance program covers the initial time series before the
first explicit program, or through today when none exists. Freeze its
formula prior once profile and weight data allow estimation; persist that
prior in backup/restore. Missing mass/profile evidence is not fabricated.

Diary targets use a saved check-in belonging to the applicable program,
otherwise that program's inferred expenditure, goal rate and macro strategy.
The implicit program uses maintenance. Imported historical targets remain
available as a fallback when an inferred target cannot be computed.

An explicit program can be deleted to undo a mistaken creation. Retire
its check-ins and repair surviving intervals in one transaction. Its
predecessor (or the default program) covers the removed interval; later
program start dates and priors stay unchanged. Recompute the expanded
interval from retained diary and weigh-in data. The implicit default
program is derived coverage, not a deletable record.

Program dashboards use the same report series as main reports, bounded to
the program's interval. Coloured span bars identify boundaries on all plots.

## Consequences

Starting a program preserves historical dashboards and does not erase
existing intake, weights or check-ins. Recomputing interval histories costs
more than filtering only the active program, but avoids a second model or
stale historical estimate cache. Backdated starts within the active interval
are allowed only after its start; inserting overlapping or same-start
programs is rejected instead of silently replacing their history.
