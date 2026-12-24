# Reproducible example collection

All placements and publishers are hypothetical. These small files are proposed fixtures for implementation. They contain no holdings from a real instance. They are designed for a disposable test catalog. Do not submit them to production.

## Inputs

Validate each JSON document against [curation.schema.json](curation.schema.json), a proposed JSON Schema Draft 2020-12 exchange format. It is separate from the native API contract. Require unique positions and explicit review of duplicate identities beyond schema validation. Enforce URL and trusted-source restrictions separately.

| Active Curation | Setup | Expected status |
|---|---|---|
| [Sales](sales-1980.melodee-curation.json) | Ten ranked items for sales in 1980, weight 1 | 6 available, 4 missing |
| [Editors](editors.melodee-curation.json) | Four ranked items, weight 1 | 1 available, 3 missing |
| [Readers](readers.melodee-curation.json) | Three ranked items, weight 1 | 2 available, 1 missing |
| [Chronology](chronology.melodee-curation.json) | Two unranked items, one named tier. Track only. | 2 available, 0 missing |

1. Use [holdings.csv](holdings.csv) as the setup manifest for available and missing references. ExampleKey values are fixture keys only. Create playable test Releases only for available rows. Set shared preferences after resolving references.
2. Confirm alternate title “The White Album” maps to example 1. Confirm the remaster label in Readers maps to example 2. Confirm the two unknown-year “Blue, Again” rows are example 4. These are deliberate test decisions, never unconditional string rules. Resolve other rows using the manifest. Source weights are 1.
3. Activate all four once. Record the snapshot and compare the reports below. Import them again. There must be no additional active membership, fulfillment or score.
4. Test automatic acquisition by adding a qualifying playable example 2 through the normal test ingest path. Wait for automatic reconciliation, with no manual repair command.

## Assertions

- [expected-missing.csv](expected-missing.csv) has exactly four rows. The eight missing requirements collapse to counts 3, 2, 2 and 1. Minimum two returns three rows. The year for example 4 is blank. CSV must preserve the internal comma and Unicode.
- [expected-acclaim.csv](expected-acclaim.csv) covers all ten scored references. Blank source ranks mean absent. Score is the sum of six-place contributions. The White Album has four visible cards, three scoring memberships, three first places, two distinct titles and exactly 300.00 points.
- Before acquisition there are 19 targets, 11 available, 8 missing, ten unique references and one fully satisfied Curation. After acquisition there are 14 available, 5 missing requirements, three distinct missing references and two completed Curations. Readers is newly complete. Paper Satellites leaves Wanted with one fulfillment event and its 209.240744 score stays constant.
- Selecting only Editors and Readers gives the White Album 200.00. Filtering global results to that same Release retains 300.00. Changing Chronology to an explicitly weighted inclusion at weight 1 adds 10 points per member with no extra first place.

## Parser and negative fixtures

[Ranked HTML](ranked.html) has three positions with a shared rank, a navigation link and a related-list distraction. [Chronological HTML](chronological.html) has two numbered positions and a tier marker. [Review CSV](review.csv) has a blank Artist, conflicting duplicate position and invalid rank. Use these as static input or simulated responses. No network is required.

The v1 JSON format (`curation.schema.json`) allows mixed ranked and `null`-rank bonus/honorable-mention entries within `"ordering": "ranked"` (provided at least one entry carries an integer `rank`), optional ranks in `"ordering": "custom"`, explicit MusicBrainz UUID fields (`musicbrainzReleaseGroupId`, `musicbrainzReleaseId`, `musicbrainzArtistId`), and an optional `targets` array per entry for Extended (`CUR-15`) split multi-album placements. Never fabricate a numeric rank.
