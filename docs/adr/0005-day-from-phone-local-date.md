# A day is the phone's local date at the time of logging

Each log entry and weigh-in stores the UTC instant, the phone's IANA
time zone, and the local date the phone reported. The local date is
what assigns an entry to a day; the server never re-derives it from its
own clock or a profile time zone. This keeps days stable when
travelling (an entry logged at 23:00 in Vancouver stays on that date
even when viewed from Toronto) and matches how MacroFactor behaves.
