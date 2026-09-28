# Nutrients stored per 100 g; logging is by named portion

Every food stores its nutrient profile per 100 g, plus a list of named
portions with gram weights ("1 medium" = 118 g, "1 serving (label)" =
40 g). A log entry is `quantity × portion`, and also snapshots its
computed nutrients. This fixes the SparkyFitness pain point where
logging defaults to raw grams: USDA, CNF and label data already provide
household portions, and we import them as first-class choices and
remember the last portion used per food. Nutrients are rows keyed by a
nutrient registry (not columns), so all US and Canadian label fields
fit without schema churn.
