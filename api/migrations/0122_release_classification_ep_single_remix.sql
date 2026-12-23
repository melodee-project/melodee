-- Add 'ep', 'single', and 'remix' to the allowed Release classifications.

ALTER TABLE release
    DROP CONSTRAINT IF EXISTS release_classification_known;

ALTER TABLE release
    ADD CONSTRAINT release_classification_known CHECK (
        classification IN (
            'studio', 'ep', 'single', 'live', 'compilation', 'remix',
            'soundtrack', 'original_cast', 'classical', 'spoken_word', 'other'
        )
    );
