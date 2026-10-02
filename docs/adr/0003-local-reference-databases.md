# Import reference food databases locally; Open Food Facts on demand

USDA FoodData Central (public domain) and the Canadian Nutrient File
(Open Government Licence – Canada) are downloaded in bulk and imported
into SQLite with FTS5 search, instead of calling their APIs at request
time. This makes search fast, offline-capable and free of rate limits,
and lets the AI describe feature search the database directly. Open
Food Facts is queried live only for barcode misses — it has the best
Canadian packaged-food coverage — and every hit is cached locally as a
food. SparkyFitness (`SparkyFitnessServer/integrations/usda`,
`.../openfoodfacts`) is used as a reference for field mapping only; its
code is GPL-3.0 and is not copied.

## Normalization amendment

The OFF HTTP and CSV adapters share normalization in `tracker-import`.
Barcode misses now retain the same supported nutrient set as CSV imports,
including ALA/EPA/DHA, soluble/insoluble fibre, chromium, molybdenum and
chloride when OFF supplies valid amounts. Unknown values remain absent,
not zero. Both adapters retain kcal/kJ fallback, registry-unit conversion,
plausibility validation and UPC-E storage rules. Volume-only servings do
not imply gram mass. Existing CSV versus HTTP unnamed-serving labels are
preserved as an explicit presentation policy; their masses are identical.
This adds previously omitted HTTP nutrients without changing network,
cache, country-selection or bulk streaming behavior. Existing cached foods
are not rewritten.
