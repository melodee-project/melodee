-- S4-02/S4-C3 — Canonical genre vocabulary, Track ratings/dislikes and
-- listener playback preferences.
--
-- The genre registry is deliberately closed: a fixed 128-entry ID3 baseline
-- (indices 0-127) plus the Melodee Christmas extension (index 128). Imported tag
-- text maps through a controlled alias table; unknown text never creates a new
-- canonical genre, so ingestion cannot multiply genres from arbitrary provider
-- strings. The upstream list/version remains a validation item; the baseline is
-- versioned here and in src/genres.rs.
--
-- Ratings, dislikes and favorites are separate facts on the canonical Track.
-- Genre exclusions affect automatic playback selection only; explicit search,
-- detail and playback are unaffected. No binary column is introduced.

CREATE TABLE genre (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    id3_index INTEGER NOT NULL,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    is_extension BOOLEAN NOT NULL DEFAULT FALSE,
    CONSTRAINT genre_public_id_unique UNIQUE (public_id),
    CONSTRAINT genre_index_unique UNIQUE (id3_index),
    CONSTRAINT genre_name_key_unique UNIQUE (name_key),
    CONSTRAINT genre_index_range CHECK (id3_index BETWEEN 0 AND 1000),
    CONSTRAINT genre_name_length CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    CONSTRAINT genre_name_key_shape CHECK (name_key ~ '^[a-z0-9 ]+$')
);

CREATE TABLE genre_alias (
    alias_key TEXT PRIMARY KEY,
    genre_id BIGINT NOT NULL REFERENCES genre (id),
    CONSTRAINT genre_alias_key_shape CHECK (alias_key ~ '^[a-z0-9 ]+$')
);

INSERT INTO genre (public_id, id3_index, name, name_key, is_extension) VALUES
    (gen_random_uuid(), 0, 'Blues', 'blues', FALSE),
    (gen_random_uuid(), 1, 'Classic Rock', 'classic rock', FALSE),
    (gen_random_uuid(), 2, 'Country', 'country', FALSE),
    (gen_random_uuid(), 3, 'Dance', 'dance', FALSE),
    (gen_random_uuid(), 4, 'Disco', 'disco', FALSE),
    (gen_random_uuid(), 5, 'Funk', 'funk', FALSE),
    (gen_random_uuid(), 6, 'Grunge', 'grunge', FALSE),
    (gen_random_uuid(), 7, 'Hip-Hop', 'hip hop', FALSE),
    (gen_random_uuid(), 8, 'Jazz', 'jazz', FALSE),
    (gen_random_uuid(), 9, 'Metal', 'metal', FALSE),
    (gen_random_uuid(), 10, 'New Age', 'new age', FALSE),
    (gen_random_uuid(), 11, 'Oldies', 'oldies', FALSE),
    (gen_random_uuid(), 12, 'Other', 'other', FALSE),
    (gen_random_uuid(), 13, 'Pop', 'pop', FALSE),
    (gen_random_uuid(), 14, 'R&B', 'r and b', FALSE),
    (gen_random_uuid(), 15, 'Rap', 'rap', FALSE),
    (gen_random_uuid(), 16, 'Reggae', 'reggae', FALSE),
    (gen_random_uuid(), 17, 'Rock', 'rock', FALSE),
    (gen_random_uuid(), 18, 'Techno', 'techno', FALSE),
    (gen_random_uuid(), 19, 'Industrial', 'industrial', FALSE),
    (gen_random_uuid(), 20, 'Alternative', 'alternative', FALSE),
    (gen_random_uuid(), 21, 'Ska', 'ska', FALSE),
    (gen_random_uuid(), 22, 'Death Metal', 'death metal', FALSE),
    (gen_random_uuid(), 23, 'Pranks', 'pranks', FALSE),
    (gen_random_uuid(), 24, 'Soundtrack', 'soundtrack', FALSE),
    (gen_random_uuid(), 25, 'Euro-Techno', 'euro techno', FALSE),
    (gen_random_uuid(), 26, 'Ambient', 'ambient', FALSE),
    (gen_random_uuid(), 27, 'Trip-Hop', 'trip hop', FALSE),
    (gen_random_uuid(), 28, 'Vocal', 'vocal', FALSE),
    (gen_random_uuid(), 29, 'Jazz+Funk', 'jazz funk', FALSE),
    (gen_random_uuid(), 30, 'Fusion', 'fusion', FALSE),
    (gen_random_uuid(), 31, 'Trance', 'trance', FALSE),
    (gen_random_uuid(), 32, 'Classical', 'classical', FALSE),
    (gen_random_uuid(), 33, 'Instrumental', 'instrumental', FALSE),
    (gen_random_uuid(), 34, 'Acid', 'acid', FALSE),
    (gen_random_uuid(), 35, 'House', 'house', FALSE),
    (gen_random_uuid(), 36, 'Game', 'game', FALSE),
    (gen_random_uuid(), 37, 'Sound Clip', 'sound clip', FALSE),
    (gen_random_uuid(), 38, 'Gospel', 'gospel', FALSE),
    (gen_random_uuid(), 39, 'Noise', 'noise', FALSE),
    (gen_random_uuid(), 40, 'AlternRock', 'alternrock', FALSE),
    (gen_random_uuid(), 41, 'Bass', 'bass', FALSE),
    (gen_random_uuid(), 42, 'Soul', 'soul', FALSE),
    (gen_random_uuid(), 43, 'Punk', 'punk', FALSE),
    (gen_random_uuid(), 44, 'Space', 'space', FALSE),
    (gen_random_uuid(), 45, 'Meditative', 'meditative', FALSE),
    (gen_random_uuid(), 46, 'Instrumental Pop', 'instrumental pop', FALSE),
    (gen_random_uuid(), 47, 'Instrumental Rock', 'instrumental rock', FALSE),
    (gen_random_uuid(), 48, 'Ethnic', 'ethnic', FALSE),
    (gen_random_uuid(), 49, 'Gothic', 'gothic', FALSE),
    (gen_random_uuid(), 50, 'Darkwave', 'darkwave', FALSE),
    (gen_random_uuid(), 51, 'Techno-Industrial', 'techno industrial', FALSE),
    (gen_random_uuid(), 52, 'Electronic', 'electronic', FALSE),
    (gen_random_uuid(), 53, 'Pop-Folk', 'pop folk', FALSE),
    (gen_random_uuid(), 54, 'Eurodance', 'eurodance', FALSE),
    (gen_random_uuid(), 55, 'Dream', 'dream', FALSE),
    (gen_random_uuid(), 56, 'Southern Rock', 'southern rock', FALSE),
    (gen_random_uuid(), 57, 'Comedy', 'comedy', FALSE),
    (gen_random_uuid(), 58, 'Cult', 'cult', FALSE),
    (gen_random_uuid(), 59, 'Gangsta', 'gangsta', FALSE),
    (gen_random_uuid(), 60, 'Top 40', 'top 40', FALSE),
    (gen_random_uuid(), 61, 'Christian Rap', 'christian rap', FALSE),
    (gen_random_uuid(), 62, 'Pop/Funk', 'pop funk', FALSE),
    (gen_random_uuid(), 63, 'Jungle', 'jungle', FALSE),
    (gen_random_uuid(), 64, 'Native American', 'native american', FALSE),
    (gen_random_uuid(), 65, 'Cabaret', 'cabaret', FALSE),
    (gen_random_uuid(), 66, 'New Wave', 'new wave', FALSE),
    (gen_random_uuid(), 67, 'Psychedelic', 'psychedelic', FALSE),
    (gen_random_uuid(), 68, 'Rave', 'rave', FALSE),
    (gen_random_uuid(), 69, 'Showtunes', 'showtunes', FALSE),
    (gen_random_uuid(), 70, 'Trailer', 'trailer', FALSE),
    (gen_random_uuid(), 71, 'Lo-Fi', 'lo fi', FALSE),
    (gen_random_uuid(), 72, 'Tribal', 'tribal', FALSE),
    (gen_random_uuid(), 73, 'Acid Punk', 'acid punk', FALSE),
    (gen_random_uuid(), 74, 'Acid Jazz', 'acid jazz', FALSE),
    (gen_random_uuid(), 75, 'Polka', 'polka', FALSE),
    (gen_random_uuid(), 76, 'Retro', 'retro', FALSE),
    (gen_random_uuid(), 77, 'Musical', 'musical', FALSE),
    (gen_random_uuid(), 78, 'Rock & Roll', 'rock and roll', FALSE),
    (gen_random_uuid(), 79, 'Hard Rock', 'hard rock', FALSE),
    (gen_random_uuid(), 80, 'Folk', 'folk', FALSE),
    (gen_random_uuid(), 81, 'Folk-Rock', 'folk rock', FALSE),
    (gen_random_uuid(), 82, 'National Folk', 'national folk', FALSE),
    (gen_random_uuid(), 83, 'Swing', 'swing', FALSE),
    (gen_random_uuid(), 84, 'Fast Fusion', 'fast fusion', FALSE),
    (gen_random_uuid(), 85, 'Bebob', 'bebob', FALSE),
    (gen_random_uuid(), 86, 'Latin', 'latin', FALSE),
    (gen_random_uuid(), 87, 'Revival', 'revival', FALSE),
    (gen_random_uuid(), 88, 'Celtic', 'celtic', FALSE),
    (gen_random_uuid(), 89, 'Bluegrass', 'bluegrass', FALSE),
    (gen_random_uuid(), 90, 'Avantgarde', 'avantgarde', FALSE),
    (gen_random_uuid(), 91, 'Gothic Rock', 'gothic rock', FALSE),
    (gen_random_uuid(), 92, 'Progressive Rock', 'progressive rock', FALSE),
    (gen_random_uuid(), 93, 'Psychedelic Rock', 'psychedelic rock', FALSE),
    (gen_random_uuid(), 94, 'Symphonic Rock', 'symphonic rock', FALSE),
    (gen_random_uuid(), 95, 'Slow Rock', 'slow rock', FALSE),
    (gen_random_uuid(), 96, 'Big Band', 'big band', FALSE),
    (gen_random_uuid(), 97, 'Chorus', 'chorus', FALSE),
    (gen_random_uuid(), 98, 'Easy Listening', 'easy listening', FALSE),
    (gen_random_uuid(), 99, 'Acoustic', 'acoustic', FALSE),
    (gen_random_uuid(), 100, 'Humour', 'humour', FALSE),
    (gen_random_uuid(), 101, 'Speech', 'speech', FALSE),
    (gen_random_uuid(), 102, 'Chanson', 'chanson', FALSE),
    (gen_random_uuid(), 103, 'Opera', 'opera', FALSE),
    (gen_random_uuid(), 104, 'Chamber Music', 'chamber music', FALSE),
    (gen_random_uuid(), 105, 'Sonata', 'sonata', FALSE),
    (gen_random_uuid(), 106, 'Symphony', 'symphony', FALSE),
    (gen_random_uuid(), 107, 'Booty Bass', 'booty bass', FALSE),
    (gen_random_uuid(), 108, 'Primus', 'primus', FALSE),
    (gen_random_uuid(), 109, 'Porn Groove', 'porn groove', FALSE),
    (gen_random_uuid(), 110, 'Satire', 'satire', FALSE),
    (gen_random_uuid(), 111, 'Slow Jam', 'slow jam', FALSE),
    (gen_random_uuid(), 112, 'Club', 'club', FALSE),
    (gen_random_uuid(), 113, 'Tango', 'tango', FALSE),
    (gen_random_uuid(), 114, 'Samba', 'samba', FALSE),
    (gen_random_uuid(), 115, 'Folklore', 'folklore', FALSE),
    (gen_random_uuid(), 116, 'Ballad', 'ballad', FALSE),
    (gen_random_uuid(), 117, 'Power Ballad', 'power ballad', FALSE),
    (gen_random_uuid(), 118, 'Rhythmic Soul', 'rhythmic soul', FALSE),
    (gen_random_uuid(), 119, 'Freestyle', 'freestyle', FALSE),
    (gen_random_uuid(), 120, 'Duet', 'duet', FALSE),
    (gen_random_uuid(), 121, 'Punk Rock', 'punk rock', FALSE),
    (gen_random_uuid(), 122, 'Drum Solo', 'drum solo', FALSE),
    (gen_random_uuid(), 123, 'A Cappella', 'a cappella', FALSE),
    (gen_random_uuid(), 124, 'Euro-House', 'euro house', FALSE),
    (gen_random_uuid(), 125, 'Dance Hall', 'dance hall', FALSE),
    (gen_random_uuid(), 126, 'Goa', 'goa', FALSE),
    (gen_random_uuid(), 127, 'Drum & Bass', 'drum and bass', FALSE),
    (gen_random_uuid(), 128, 'Christmas', 'christmas', TRUE);

INSERT INTO genre_alias (alias_key, genre_id) SELECT 'a capella', g.id FROM genre g WHERE g.name_key = 'a cappella';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'acappella', g.id FROM genre g WHERE g.name_key = 'a cappella';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'alt rock', g.id FROM genre g WHERE g.name_key = 'alternative';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'altrock', g.id FROM genre g WHERE g.name_key = 'alternative';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'bebop', g.id FROM genre g WHERE g.name_key = 'bebob';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'christian', g.id FROM genre g WHERE g.name_key = 'gospel';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'christian rock', g.id FROM genre g WHERE g.name_key = 'gospel';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'christmas', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'classic', g.id FROM genre g WHERE g.name_key = 'classical';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'classical music', g.id FROM genre g WHERE g.name_key = 'classical';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'contemporary christian', g.id FROM genre g WHERE g.name_key = 'gospel';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'dance hall', g.id FROM genre g WHERE g.name_key = 'dance hall';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'dance music', g.id FROM genre g WHERE g.name_key = 'dance';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'dnb', g.id FROM genre g WHERE g.name_key = 'drum and bass';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'drum n bass', g.id FROM genre g WHERE g.name_key = 'drum and bass';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'euro house', g.id FROM genre g WHERE g.name_key = 'euro house';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'edm', g.id FROM genre g WHERE g.name_key = 'electronic';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'electronica', g.id FROM genre g WHERE g.name_key = 'electronic';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'festive', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'game soundtrack', g.id FROM genre g WHERE g.name_key = 'game';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'heavy metal', g.id FROM genre g WHERE g.name_key = 'hard rock';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'hiphop', g.id FROM genre g WHERE g.name_key = 'hip hop';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'holiday', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'holidays', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'indie', g.id FROM genre g WHERE g.name_key = 'alternative';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'indie rock', g.id FROM genre g WHERE g.name_key = 'alternative';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'jazz funk', g.id FROM genre g WHERE g.name_key = 'jazz funk';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'lo fi', g.id FROM genre g WHERE g.name_key = 'lo fi';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'lofi', g.id FROM genre g WHERE g.name_key = 'lo fi';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'original soundtrack', g.id FROM genre g WHERE g.name_key = 'soundtrack';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'ost', g.id FROM genre g WHERE g.name_key = 'soundtrack';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'r and b', g.id FROM genre g WHERE g.name_key = 'r and b';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'rhythm and blues', g.id FROM genre g WHERE g.name_key = 'r and b';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'rnb', g.id FROM genre g WHERE g.name_key = 'r and b';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'rock n roll', g.id FROM genre g WHERE g.name_key = 'rock and roll';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'seasonal', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'singer songwriter', g.id FROM genre g WHERE g.name_key = 'vocal';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'top40', g.id FROM genre g WHERE g.name_key = 'top 40';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'video game', g.id FROM genre g WHERE g.name_key = 'game';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'x mas', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'xmas', g.id FROM genre g WHERE g.name_key = 'christmas';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'indie pop', g.id FROM genre g WHERE g.name_key = 'alternative';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'synthpop', g.id FROM genre g WHERE g.name_key = 'techno';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'adult contemporary', g.id FROM genre g WHERE g.name_key = 'easy listening';
INSERT INTO genre_alias (alias_key, genre_id) SELECT 'orchestral', g.id FROM genre g WHERE g.name_key = 'symphony';

CREATE TABLE track_genre (
    track_id BIGINT NOT NULL REFERENCES track (id),
    genre_id BIGINT NOT NULL REFERENCES genre (id),
    source TEXT NOT NULL DEFAULT 'tag',
    assigned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (track_id, genre_id),
    CONSTRAINT track_genre_source_length CHECK (char_length(btrim(source)) BETWEEN 1 AND 100)
);

CREATE INDEX track_genre_genre_idx ON track_genre (genre_id);

CREATE TABLE account_genre_exclusion (
    account_id BIGINT NOT NULL REFERENCES account (id),
    genre_id BIGINT NOT NULL REFERENCES genre (id),
    excluded_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, genre_id)
);

CREATE TABLE track_rating (
    account_id BIGINT NOT NULL REFERENCES account (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    rating SMALLINT NOT NULL,
    rated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, track_id),
    CONSTRAINT track_rating_range CHECK (rating BETWEEN 1 AND 5),
    CONSTRAINT track_rating_source_length CHECK (char_length(btrim(source)) BETWEEN 1 AND 100)
);

CREATE INDEX track_rating_track_idx ON track_rating (track_id);

CREATE TABLE track_dislike (
    account_id BIGINT NOT NULL REFERENCES account (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    disliked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, track_id),
    CONSTRAINT track_dislike_source_length CHECK (char_length(btrim(source)) BETWEEN 1 AND 100)
);

CREATE INDEX track_dislike_track_idx ON track_dislike (track_id);

CREATE TABLE account_listener_preference (
    account_id BIGINT PRIMARY KEY REFERENCES account (id),
    autoplay_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    prefer_lossless BOOLEAN NOT NULL DEFAULT FALSE,
    scrobble_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
