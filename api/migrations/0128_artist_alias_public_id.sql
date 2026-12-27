-- Stable public UUID for administrative Artist alias management (list, update, delete).

ALTER TABLE artist_alias
    ADD COLUMN public_id UUID NOT NULL DEFAULT gen_random_uuid();

ALTER TABLE artist_alias
    ADD CONSTRAINT artist_alias_public_id_unique UNIQUE (public_id);
