# Final-candidate backup and restore — 2026-12-02

Candidate `audit-final-3` (source `32d28ae`, clean snapshots, local images only)
was backed up after first-run and product journeys:

```
python3 scripts/qualification.py backup --run audit-final-3
PASS recovery point complete: 21 artifacts (16353280 bytes)
PASS manifest schema: 67 applied / max 74 / PostgreSQL 17.6
PASS independent copy retrieved and re-verified: dev/qualification/audit-final-3/offhost/backup
```

The verified copy was restored into a different Compose project, network,
volumes, database container and host paths:

```
python3 scripts/qualification.py restore --run audit-final-3 \
  --backup dev/qualification/audit-final-3/offhost/backup
PASS corrupt and incomplete points refused before target creation
PASS row-level catalog/listener state matches: 3 Artists, 2 Releases, 6 Tracks,
     1 favorite, 1 rating, 1 playlist/entry, 1 listening event
PASS Storage Volume identity and marker match
PASS media bytes match (SHA-256 feff2400…), ranged HTTP 206
PASS artwork bytes match
PASS source recovery point byte-identical after restore
```

The restored inspection stack was removed after capture; the recovery point and
logs remain under the git-ignored qualification directory. **Limit:** the
independent copy lives on the same host; off-host transfer, encryption and
retrievability remain operator qualification (PROD-19).
