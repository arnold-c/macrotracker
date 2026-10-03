# Reporting date policy

Stored diary/weigh-in local days retain the phone date and recorded IANA zone;
travel or server time never reassigns stored rows (ADR 0005).

| Endpoint | Calculation/completeness boundary |
| --- | --- |
| /expenditure, /summary/today, /diary/macros, /diary/balance | Optional phone-local today; UTC when omitted |
| /weight-trend, /targets/{date} | Optional phone-local today; UTC when omitted |
| /check-ins/{date} (week start) | Explicit as_of wins over today; omission of both retains historical week-boundary confirmation |
| /programs, /programs/{id} | Requested report date is treated as today, unchanged |
| /summary/{date} | Legacy UTC completeness boundary, unchanged |
| POST /goal future-start validation | Server UTC day, unchanged |

The browser sends phone-local today for report/target requests and both today
and as_of for current confirmation. Check-in evidence stops the day before
the calculation date. Current-week confirmation can include weigh-ins after
the week boundary; explicit historical confirmation excludes later evidence.
Saved targets remain program/week scoped. No model constants or inferred
history/prior freezing policies changed.

The two intake meanings are deliberate: model evidence requires a logged day
before today; display intake includes today's nonempty, not-incomplete day.
Unknown nutrients/empty days are not zero. Reporting reuses request-local
evidence/timelines; there is no process-wide cache.

The approved additive today correction removed server-clock overload pairs.
Compatibility omission, legacy permissive read-date lookups and program end
date semantics remain distinct; tightening them is not implicit in cleanup.
See [ADR 0005](adr/0005-day-from-phone-local-date.md) and the fixed-date test
evidence in [the simplification plan](../plan-codebase-simplification.md).
