# S3-05 review addendum — 1.7.0

Review focus:

- refresh credential generation/rotation/replay/family revocation;
- 15-minute access vs 90-day family lifetime;
- disabled-account refresh rejection;
- concurrent refresh behavior;
- access-token revocation immediacy (new requests) vs open stream;
- notification token/chat handling and sanitized payloads;
- bounded subprocess output/timeout/reaping;
- new admin inventory disclosure (safe paths, failure summaries);
- migrations 0043–0047.

Reproduce:

```bash
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py --no-color
bash scripts/dev-db.sh run --test api_v1 refresh
bash scripts/dev-db.sh run --test api_v1 telegram_notifications
cargo test --locked --lib subprocess
```

This is preparation, not independent approval.
