-- Disposable real-stack seed for melodee-admin-ui integration.
-- Synthetic metadata, a synthetic non-audio object file and no production data.
\set ON_ERROR_STOP on

INSERT INTO artist (public_id, kind, display_name, name_key) VALUES
  ('11111111-1111-4111-8111-111111111111', 'group', 'Integration Artist', 'integration artist'),
  ('11111111-1111-4111-8111-111111111112', 'person', 'Second Artist', 'second artist');

INSERT INTO track (public_id, title, title_key) VALUES
  ('22222222-2222-4222-8222-222222222222', 'Integration Track', 'integration track'),
  ('33333333-3333-4333-8333-333333333333', 'Duplicate Track', 'duplicate track');

INSERT INTO release (public_id, title, title_key, release_kind, classification,
                     main_artist_id, original_year)
SELECT '44444444-4444-4444-8444-444444444444', 'Integration Release', 'integration release',
       'real', 'studio', id, 2001
FROM artist WHERE public_id = '11111111-1111-4111-8111-111111111111';

INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position)
SELECT '55555555-5555-4555-8555-555555555555', r.id, t.id, 1, 1
FROM release r, track t
WHERE r.public_id = '44444444-4444-4444-8444-444444444444'
  AND t.public_id = '22222222-2222-4222-8222-222222222222';

INSERT INTO account (public_id, display_name)
VALUES ('99999999-9999-4999-8999-999999999999', 'Integration Catalog Editor');

INSERT INTO account_capability (account_id, capability, granted_by)
SELECT id, 'admin_catalog', 'integration-seed'
FROM account WHERE public_id = '99999999-9999-4999-8999-999999999999';

INSERT INTO storage_volume (public_id, name, kind, mount_path, status, owner_epoch,
                            placement_priority, min_free_bytes, identity_marker)
VALUES
  ('66666666-6666-4666-8666-666666666666', 'integration-primary', 'local', :'vol_a',
   'active', 1, 100, 0, '.melodee-volume'),
  ('77777777-7777-4777-8777-777777777777', 'integration-target', 'local', :'vol_b',
   'active', 1, 50, 0, '.melodee-volume');

INSERT INTO media_asset (public_id, track_id, digest_algorithm, content_digest, byte_size,
                         media_format, sample_rate_hz, channel_count, duration_ms,
                         lifecycle_state)
SELECT '88888888-8888-4888-8888-888888888888', id, 'sha256', :'digest', :'bytes',
       'flac', 44100, 2, 240000, 'available'
FROM track WHERE public_id = '22222222-2222-4222-8222-222222222222';

INSERT INTO asset_location (asset_id, volume_id, relative_path, byte_size, state,
                            generation, owner_epoch, published_at)
SELECT a.id, v.id, 'objects/integration/asset.flac', :'bytes', 'published', 1, 1, now()
FROM media_asset a, storage_volume v
WHERE a.public_id = '88888888-8888-4888-8888-888888888888'
  AND v.public_id = '66666666-6666-4666-8666-666666666666';

UPDATE track
SET preferred_asset_id = (SELECT id FROM media_asset WHERE public_id = '88888888-8888-4888-8888-888888888888')
WHERE public_id = '22222222-2222-4222-8222-222222222222';

INSERT INTO track_genre (track_id, genre_id, source)
SELECT t.id, g.id, 'integration'
FROM track t, genre g
WHERE t.public_id = '22222222-2222-4222-8222-222222222222' AND g.name = 'Jazz';

INSERT INTO ingestion_operation (public_id, operation_kind, source_namespace, source_generation, discovered_at)
VALUES ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', 'ingest', 'integration', 1, now() - interval '1 day');

INSERT INTO ingestion_review (public_id, operation_id, source_generation, subject, source_path,
                              reason_code, state)
SELECT 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb', id, 1, 'Integration ambiguous release',
       'incoming/integration', 'ambiguous_match', 'open'
FROM ingestion_operation WHERE public_id = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';

INSERT INTO ingestion_review_field (review_id, field)
SELECT id, 'release_year' FROM ingestion_review WHERE public_id = 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb';
