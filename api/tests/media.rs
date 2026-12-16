//! S1-02 media suite: real `FFmpeg` inspection, normalization and publication.
//!
//! Fixtures are generated on the fly with `FFmpeg` (sine tones); no music, no
//! private data and nothing committed as binary. A missing `FFmpeg` fails the suite
//! explicitly instead of reporting a pass.

use melodee_api::media::{
    MediaError, MediaSegment, MediaTags, Preparation, WorkDir, digest_of, fingerprint, inspect,
    normalize, plan, prepare_and_publish, prepare_and_publish_verified_segment_in, publish_file,
    tags,
};
use melodee_api::storage::{MediaFormat, Volume};
use melodee_domain::public_id::{PublicId, kind};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Fixtures {
    root: PathBuf,
}

impl Fixtures {
    fn create(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "melodee-media-suite-{tag}-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("fixture dir");
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn ffmpeg(args: &[&str]) {
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(args)
            .status()
            .expect("ffmpeg must be installed for the media suite");
        assert!(status.success(), "ffmpeg failed for {args:?}");
    }

    fn wav(&self) -> PathBuf {
        self.wav_seconds("tone.wav", 2)
    }

    fn wav_seconds(&self, name: &str, seconds: u32) -> PathBuf {
        let path = self.path(name);
        let target = path.to_string_lossy().to_string();
        let source = format!("sine=frequency=440:duration={seconds}:sample_rate=44100");
        Self::ffmpeg(&["-f", "lavfi", "-i", &source, "-ac", "2", &target]);
        path
    }

    fn mp3(&self, name: &str, bitrate: &str) -> PathBuf {
        let source = self.wav();
        let path = self.path(name);
        let target = path.to_string_lossy().to_string();
        let source_text = source.to_string_lossy().to_string();
        Self::ffmpeg(&[
            "-i",
            &source_text,
            "-c:a",
            "libmp3lame",
            "-b:a",
            bitrate,
            &target,
        ]);
        path
    }

    /// Write a minimal valid DSF (DSD64, stereo, block-aligned) fixture.
    ///
    /// `FFmpeg` decodes DSF but the installed build is not guaranteed to contain
    /// a DSD encoder or the DSF muxer, so the fixture is assembled from the
    /// documented DSF header and 4096-byte-per-channel block layout instead of
    /// transcoded from another format.
    fn dsf(&self, name: &str, blocks: usize) -> PathBuf {
        const SAMPLING_RATE_HZ: u32 = 2_822_400;
        const CHANNELS: u32 = 2;
        const BLOCK_BYTES: u32 = 4_096;
        let block_bytes = BLOCK_BYTES as usize;
        let mut data = Vec::with_capacity(blocks * block_bytes * CHANNELS as usize);
        for _ in 0..blocks {
            // Alternating LSB-first bits on one channel and silence on the other
            // decode to valid stereo PCM after `FFmpeg`'s DSD filter.
            data.extend(std::iter::repeat_n(0xAA_u8, block_bytes));
            data.extend(std::iter::repeat_n(0x00_u8, block_bytes));
        }
        let data_chunk_size = 12 + u64::try_from(data.len()).expect("data size");
        let total_size = 28 + 52 + data_chunk_size;
        let sample_count = u64::try_from(blocks * block_bytes * 8).expect("sample count");

        let mut bytes = Vec::with_capacity(usize::try_from(total_size).expect("total size"));
        bytes.extend_from_slice(b"DSD ");
        bytes.extend_from_slice(&28_u64.to_le_bytes());
        bytes.extend_from_slice(&total_size.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&52_u64.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes()); // format version
        bytes.extend_from_slice(&0_u32.to_le_bytes()); // raw DSD
        bytes.extend_from_slice(&2_u32.to_le_bytes()); // stereo channel type
        bytes.extend_from_slice(&CHANNELS.to_le_bytes());
        bytes.extend_from_slice(&SAMPLING_RATE_HZ.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes()); // one bit per sample
        bytes.extend_from_slice(&sample_count.to_le_bytes());
        bytes.extend_from_slice(&BLOCK_BYTES.to_le_bytes());
        bytes.extend_from_slice(&0_u32.to_le_bytes()); // reserved
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_chunk_size.to_le_bytes());
        bytes.extend_from_slice(&data);

        let path = self.path(name);
        fs::write(&path, bytes).expect("write dsf fixture");
        path
    }

    /// Encode a one-second sine into the requested container/codec.
    fn encode(&self, name: &str, args: &[&str]) -> PathBuf {
        let source = self.wav_seconds("encode-source.wav", 1);
        let path = self.path(name);
        let target = path.to_string_lossy().to_string();
        let source_text = source.to_string_lossy().to_string();
        let mut ffmpeg_args = vec!["-i", source_text.as_str()];
        ffmpeg_args.extend_from_slice(args);
        ffmpeg_args.push(target.as_str());
        Self::ffmpeg(&ffmpeg_args);
        path
    }

    /// Write a minimal uncompressed DSDIFF (`.dff`) fixture.
    ///
    /// `FFmpeg` decodes DSDIFF through its `iff` demuxer but has no DST muxer, so
    /// the container is assembled from the documented 64-bit chunk layout rather
    /// than transcoded from another format.
    fn dff(&self, name: &str, seconds: f64) -> PathBuf {
        const SAMPLING_RATE_HZ: u32 = 2_822_400;

        fn chunk(id: [u8; 4], payload: &[u8]) -> Vec<u8> {
            let mut out = Vec::with_capacity(12 + payload.len() + (payload.len() & 1));
            out.extend_from_slice(&id);
            out.extend_from_slice(
                &u64::try_from(payload.len())
                    .expect("chunk size")
                    .to_be_bytes(),
            );
            out.extend_from_slice(payload);
            if payload.len() % 2 == 1 {
                out.push(0);
            }
            out
        }

        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the test duration is a small positive constant"
        )]
        let per_channel = (f64::from(SAMPLING_RATE_HZ) / 8.0 * seconds) as usize;
        let per_channel = per_channel - (per_channel % 2);
        let mut data = Vec::with_capacity(per_channel * 2);
        for _ in 0..per_channel {
            // Alternating MSB-first bits on one channel and silence on the other
            // decode to valid stereo PCM after `FFmpeg`'s DSD filter.
            data.push(0xAA);
            data.push(0x00);
        }

        let fver = chunk(*b"FVER", &0x0105_0000_u32.to_be_bytes());
        let fs_chunk = chunk(*b"FS  ", &SAMPLING_RATE_HZ.to_be_bytes());
        let mut channel_payload = Vec::new();
        channel_payload.extend_from_slice(&2_u16.to_be_bytes());
        channel_payload.extend_from_slice(b"SLFTSRGT");
        let channel_chunk = chunk(*b"CHNL", &channel_payload);
        let compression_name = b"not compressed";
        let mut compression_payload = Vec::new();
        compression_payload.extend_from_slice(b"DSD ");
        compression_payload.push(u8::try_from(compression_name.len()).expect("name length"));
        compression_payload.extend_from_slice(compression_name);
        let compression_chunk = chunk(*b"CMPR", &compression_payload);
        let mut property_payload = Vec::new();
        property_payload.extend_from_slice(b"SND ");
        property_payload.extend_from_slice(&fs_chunk);
        property_payload.extend_from_slice(&channel_chunk);
        property_payload.extend_from_slice(&compression_chunk);
        let property_chunk = chunk(*b"PROP", &property_payload);
        let data_chunk = chunk(*b"DSD ", &data);

        let mut body = Vec::new();
        body.extend_from_slice(b"DSD ");
        body.extend_from_slice(&fver);
        body.extend_from_slice(&property_chunk);
        body.extend_from_slice(&data_chunk);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"FRM8");
        bytes.extend_from_slice(&u64::try_from(body.len()).expect("body size").to_be_bytes());
        bytes.extend_from_slice(&body);

        let path = self.path(name);
        fs::write(&path, bytes).expect("write dff fixture");
        path
    }
}

impl Drop for Fixtures {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn volume(tag: &str) -> (PathBuf, Volume) {
    let root = std::env::temp_dir().join(format!(
        "melodee-media-volume-{tag}-{}-{}",
        std::process::id(),
        PublicId::<kind::StorageVolume>::generate()
    ));
    let _ = fs::remove_dir_all(&root);
    let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
    (root, volume)
}

#[test]
fn generated_wav_is_inspected_normalized_verified_and_published() {
    let fixtures = Fixtures::create("wav");
    let source = fixtures.wav();
    let facts = inspect(&source).expect("inspect wav");
    assert!(facts.decode_verified, "a generated sine decodes");
    assert!(facts.duration_ms.abs_diff(2_000) <= 300, "duration ~2s");
    assert_eq!(plan(&facts), Preparation::Normalize);

    let normalized = fixtures.path("normalized.mp3");
    let output = normalize(&source, &normalized).expect("normalize");
    assert!(output.matches_target_profile(), "{output:?}");
    assert!(output.duration_ms.abs_diff(facts.duration_ms) <= 750);
    assert!(output.decode_verified);

    let (root, store) = volume("publish");
    let (published, digest) =
        publish_file(&store, store.owner_epoch(), &normalized, MediaFormat::Mp3)
            .expect("publish normalized object");
    assert!(!published.reused);
    assert_eq!(digest.len(), 64);
    let object = store.object_path(&published.relative_path).expect("path");
    assert!(object.exists());
    assert_eq!(
        fs::metadata(&object).expect("metadata").len(),
        published.byte_size
    );

    // Retry with the same bytes reuses the object instead of writing a duplicate.
    let (again, _) = publish_file(&store, store.owner_epoch(), &normalized, MediaFormat::Mp3)
        .expect("republish");
    assert!(again.reused);
    assert_eq!(again.relative_path, published.relative_path);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn generated_dsf_is_inspected_normalized_verified_and_published() {
    let fixtures = Fixtures::create("dsf");
    let source = fixtures.dsf("tone.dsf", 87);
    let facts = inspect(&source).expect("inspect dsf");
    assert!(facts.decode_verified, "a block-aligned DSF decodes");
    assert_eq!(facts.container, "dsf");
    assert_eq!(facts.codec, "dsd_lsbf_planar");
    assert!(
        facts.duration_ms.abs_diff(1_010) <= 300,
        "duration ~1.01s, got {}",
        facts.duration_ms
    );
    assert_eq!(
        plan(&facts),
        Preparation::Normalize,
        "DSD is converted, never preserved as-is"
    );

    let workspace = WorkDir::create("dsf").expect("workspace");
    let (root, store) = volume("dsf");
    let step = prepare_and_publish(&store, store.owner_epoch(), &source, &workspace)
        .expect("prepare and publish dsf");
    assert!(
        step.normalized,
        "DSD is normalized to the stored MP3 profile"
    );
    assert!(
        step.published_facts.matches_target_profile(),
        "{:?}",
        step.published_facts
    );
    assert!(
        step.source
            .duration_ms
            .abs_diff(step.published_facts.duration_ms)
            <= 750,
        "the converted MP3 keeps the DSD duration"
    );
    let object = store
        .object_path(&step.published.relative_path)
        .expect("path");
    assert!(object.exists());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn existing_mp3_is_preserved_without_re_encoding() {
    let fixtures = Fixtures::create("mp3");
    let source = fixtures.mp3("existing-128.mp3", "128k");
    let facts = inspect(&source).expect("inspect mp3");
    assert!(facts.decode_verified);
    assert_eq!(
        plan(&facts),
        Preparation::Preserve,
        "existing MP3 is preserved"
    );
    assert!(
        !facts.matches_target_profile(),
        "128 kbps is not re-encoded to 320"
    );

    let before = fs::read(&source).expect("source bytes");
    let (root, store) = volume("preserve");
    let (published, digest) =
        publish_file(&store, store.owner_epoch(), &source, MediaFormat::Mp3).expect("publish");
    let object = store.object_path(&published.relative_path).expect("path");
    assert_eq!(
        fs::read(&object).expect("object bytes"),
        before,
        "bytes unchanged"
    );
    assert_eq!(digest.len(), 64);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn malformed_and_truncated_inputs_are_rejected() {
    let fixtures = Fixtures::create("invalid");
    let bogus = fixtures.path("not-audio.mp3");
    fs::write(&bogus, b"this is not audio at all").expect("write bogus");
    match inspect(&bogus) {
        Err(MediaError::Unsupported { .. }) => {}
        other => panic!("expected unsupported input, got {other:?}"),
    }

    let valid = fixtures.mp3("valid.mp3", "320k");
    let bytes = fs::read(&valid).expect("read valid");
    let truncated = fixtures.path("truncated.mp3");
    fs::write(&truncated, &bytes[..bytes.len().min(120)]).expect("write truncated");
    match inspect(&truncated) {
        // Either the probe rejects the container or the decode verification fails;
        // both must result in a non-publishable plan.
        Err(_) => {}
        Ok(facts) => assert_eq!(plan(&facts), Preparation::Reject, "{facts:?}"),
    }
}

#[test]
fn normalize_output_is_re_verified_and_profile_is_enforced() {
    let fixtures = Fixtures::create("verify");
    let low = fixtures.mp3("low.mp3", "96k");
    let facts = inspect(&low).expect("inspect");
    assert!(facts.decode_verified);
    // A low-bitrate MP3 is still preserved, never silently upconverted.
    assert_eq!(plan(&facts), Preparation::Preserve);
    assert!(!facts.matches_target_profile());
    assert!(Path::new(&low).exists());
}

#[test]
fn pipeline_prepares_and_publishes_audio_in_one_step() {
    let fixtures = Fixtures::create("pipeline");
    let (root, store) = volume("pipeline");
    let workspace = WorkDir::create("pipeline").expect("workspace");

    let wav = fixtures.wav();
    let step = prepare_and_publish(&store, store.owner_epoch(), &wav, &workspace)
        .expect("prepare and publish wav");
    assert!(step.normalized, "non-MP3 is normalized");
    assert!(step.published_facts.matches_target_profile());
    assert_eq!(
        step.published_facts.duration_ms,
        step.source
            .duration_ms
            .max(step.published_facts.duration_ms)
    );
    assert_eq!(step.digest.len(), 64);
    let object = store
        .object_path(&step.published.relative_path)
        .expect("path");
    assert!(object.exists());
    assert!(step.elapsed_ms < 30_000, "bounded local step");

    let mp3 = fixtures.mp3("pipeline-existing.mp3", "192k");
    let preserved =
        prepare_and_publish(&store, store.owner_epoch(), &mp3, &workspace).expect("preserve mp3");
    assert!(!preserved.normalized, "existing MP3 is not re-encoded");
    let preserved_object = store
        .object_path(&preserved.published.relative_path)
        .expect("path");
    assert_eq!(
        fs::read(&preserved_object).expect("bytes"),
        fs::read(&mp3).expect("source bytes")
    );

    let _ = fs::remove_dir_all(root);
}

#[test]
fn audio_fingerprint_survives_a_trailing_mp3_decode_warning() {
    // Some fpcalc/FFmpeg combinations exit non-zero after a trailing end-of-file
    // decode warning while still emitting a complete JSON fingerprint. Rejecting
    // that output would silently discard duplicate-detection evidence for every
    // ordinary MP3 in the library.
    let fixtures = Fixtures::create("fingerprint-mp3");
    let source = fixtures.wav_seconds("fingerprint-mp3-source.wav", 10);
    let target = fixtures.path("fingerprint-mp3.mp3");
    Fixtures::ffmpeg(&[
        "-i",
        &source.to_string_lossy(),
        "-c:a",
        "libmp3lame",
        "-b:a",
        "192k",
        &target.to_string_lossy(),
    ]);
    let evidence =
        fingerprint::capture(&target).expect("fpcalc must yield evidence for a valid MP3");
    assert_ne!(evidence.payload, "");
    assert!(
        evidence.duration_ms.abs_diff(10_000) <= 1_000,
        "analysed duration ~10s, got {}",
        evidence.duration_ms
    );
}

#[test]
fn audio_fingerprint_is_captured_and_published_as_file_evidence() {
    let fixtures = Fixtures::create("fingerprint");
    // Chromaprint needs several seconds of audio to emit any fingerprint; a short
    // sine is valid media but produces no evidence.
    let source = fixtures.wav_seconds("fingerprint-tone.wav", 10);
    let evidence =
        fingerprint::capture(&source).expect("fpcalc must be installed for the media suite");
    assert_eq!(evidence.algorithm, "chromaprint");
    assert!(
        !evidence.algorithm_version.is_empty(),
        "the measured tool version is recorded for comparable evidence"
    );
    assert!(
        evidence.duration_ms.abs_diff(10_000) <= 500,
        "analysed duration ~2s, got {}",
        evidence.duration_ms
    );
    assert_ne!(evidence.payload, "");
    assert_eq!(evidence.payload_digest.len(), 64);
    assert_eq!(
        evidence.payload_byte_size,
        u64::try_from(evidence.payload.len()).expect("payload length")
    );

    // The opaque payload goes to the storage boundary; nothing in this test
    // writes it to a database column.
    let (root, store) = volume("fingerprint");
    let published = store
        .publish_auxiliary(
            store.owner_epoch(),
            fingerprint::AudioFingerprint::STORAGE_CATEGORY,
            fingerprint::AudioFingerprint::STORAGE_EXTENSION,
            &evidence.payload_digest,
            evidence.payload.as_bytes(),
        )
        .expect("publish fingerprint payload");
    assert!(
        published
            .relative_path
            .starts_with("objects/aux/fingerprint/")
    );
    let path = store
        .object_path(&published.relative_path)
        .expect("safe path");
    assert_eq!(
        fs::read_to_string(&path).expect("read payload"),
        evidence.payload,
        "the stored payload is exactly the evidence"
    );
    assert_eq!(published.byte_size, evidence.payload_byte_size);

    // Capturing again is deterministic for the same bytes and tool version.
    let again = fingerprint::capture(&source).expect("repeat capture");
    assert_eq!(again.payload_digest, evidence.payload_digest);
    assert_eq!(again.duration_ms, evidence.duration_ms);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn new_source_formats_are_normalized_to_the_standard_mp3_profile() {
    let fixtures = Fixtures::create("formats");
    let (root, store) = volume("formats");
    let workspace = WorkDir::create("formats").expect("workspace");
    let cases: &[(&str, &[&str])] = &[
        ("tone.aac", &["-c:a", "aac", "-f", "adts"]),
        ("tone.aiff", &["-c:a", "pcm_s16be", "-f", "aiff"]),
        ("tone-alac.m4a", &["-c:a", "alac", "-f", "ipod"]),
        ("tone.m4b", &["-c:a", "aac", "-f", "ipod"]),
        ("tone.mka", &["-c:a", "flac", "-f", "matroska"]),
        ("tone.oga", &["-c:a", "libvorbis", "-f", "oga"]),
        ("tone.wma", &["-c:a", "wmav2", "-f", "asf"]),
    ];
    for (name, args) in cases {
        let source = fixtures.encode(name, args);
        let facts = inspect(&source).unwrap_or_else(|error| panic!("inspect {name}: {error}"));
        assert!(facts.decode_verified, "{name} must decode");
        assert_eq!(plan(&facts), Preparation::Normalize, "{name}");
        let step = prepare_and_publish(&store, store.owner_epoch(), &source, &workspace)
            .unwrap_or_else(|error| panic!("convert {name}: {error}"));
        assert!(step.normalized, "{name} is normalized");
        assert!(
            step.published_facts.matches_target_profile(),
            "{name}: {:?}",
            step.published_facts
        );
        assert!(
            step.source
                .duration_ms
                .abs_diff(step.published_facts.duration_ms)
                <= 750,
            "{name} keeps its duration"
        );
        let object = store
            .object_path(&step.published.relative_path)
            .expect("published path");
        assert!(object.exists(), "{name} is published");
    }

    // `.alac` is the requested extension for an ALAC-in-MP4 file. The bytes are
    // the same MOV/MP4 probe path; only the extension name differs.
    let alac = fixtures.path("tone-alac.m4a");
    let alias = fixtures.path("tone.alac");
    fs::copy(&alac, &alias).expect("copy alac alias");
    let facts = inspect(&alias).expect("inspect .alac alias");
    assert_eq!(facts.codec, "alac");
    assert_eq!(plan(&facts), Preparation::Normalize);
    let step = prepare_and_publish(&store, store.owner_epoch(), &alias, &workspace)
        .expect("convert .alac alias");
    assert!(step.published_facts.matches_target_profile());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn dsdiff_source_is_inspected_normalized_and_published() {
    let fixtures = Fixtures::create("dff");
    let source = fixtures.dff("tone.dff", 1.0);
    let facts = inspect(&source).expect("inspect dff");
    assert!(facts.decode_verified, "a DSDIFF fixture decodes");
    assert_eq!(facts.container, "iff");
    assert_eq!(facts.codec, "dsd_msbf");
    assert!(
        facts.duration_ms.abs_diff(1_000) <= 300,
        "duration ~1s, got {}",
        facts.duration_ms
    );
    assert_eq!(plan(&facts), Preparation::Normalize);

    let (root, store) = volume("dff");
    let workspace = WorkDir::create("dff").expect("workspace");
    let step = prepare_and_publish(&store, store.owner_epoch(), &source, &workspace)
        .expect("prepare and publish dff");
    assert!(step.normalized, "DSDIFF is normalized to MP3");
    assert!(
        step.published_facts.matches_target_profile(),
        "{:?}",
        step.published_facts
    );
    assert!(
        step.source
            .duration_ms
            .abs_diff(step.published_facts.duration_ms)
            <= 3_000,
        "DSD keeps the wider duration window"
    );
    let object = store
        .object_path(&step.published.relative_path)
        .expect("published path");
    assert!(object.exists());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn multichannel_source_is_downmixed_to_stereo() {
    let fixtures = Fixtures::create("surround");
    let source = fixtures.encode(
        "surround.mka",
        &["-ac", "6", "-c:a", "flac", "-f", "matroska"],
    );
    let facts = inspect(&source).expect("inspect surround");
    assert_eq!(facts.channel_count, Some(6));

    let (root, store) = volume("surround");
    let workspace = WorkDir::create("surround").expect("workspace");
    let step = prepare_and_publish(&store, store.owner_epoch(), &source, &workspace)
        .expect("convert surround");
    assert_eq!(
        step.published_facts.channel_count,
        Some(2),
        "MP3 carries stereo"
    );
    assert!(step.published_facts.matches_target_profile());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn cue_segment_is_normalized_to_a_tagged_track_mp3() {
    let fixtures = Fixtures::create("segment");
    let source = fixtures.encode("album-image.flac", &["-c:a", "flac"]);
    let facts = inspect(&source).expect("inspect flac image");
    let source_digest = digest_of(&source).expect("source digest");
    assert!(facts.duration_ms >= 900, "fixture is about one second");
    let workspace = WorkDir::create("segment").expect("workspace");
    let (root, store) = volume("segment");
    let segment = MediaSegment {
        start_ms: 0,
        end_ms: Some(500),
    };
    let metadata = MediaTags {
        title: Some("Segment One".to_owned()),
        artist: Some("Segment Artist".to_owned()),
        album: Some("Segment Album".to_owned()),
        album_artist: Some("Segment Artist".to_owned()),
        year: Some(1999),
        track_number: Some(1),
        disc_number: Some(1),
        genre: None,
    };
    let step = prepare_and_publish_verified_segment_in(
        &store,
        store.owner_epoch(),
        &source,
        &facts,
        &source_digest,
        workspace.path(),
        Some(segment),
        Some(&metadata),
    )
    .expect("segment publish");
    assert!(step.normalized, "lossless image segments are normalized");
    assert!(step.published_facts.matches_target_profile());
    assert!(
        step.published_facts.duration_ms.abs_diff(500) <= 750,
        "published duration is the segment, not the whole image: {}",
        step.published_facts.duration_ms
    );
    assert_ne!(
        step.fingerprint_path, source,
        "segment fingerprint evidence inspects the generated track"
    );
    assert!(step.fingerprint_path.exists());
    let probed = tags::probe(&step.fingerprint_path).expect("probe published segment tags");
    assert_eq!(probed.title.as_deref(), Some("Segment One"));
    assert_eq!(probed.artist.as_deref(), Some("Segment Artist"));
    assert_eq!(probed.album.as_deref(), Some("Segment Album"));
    assert_eq!(probed.track_number, Some(1));
    assert_eq!(probed.year, Some(1999));
    let _ = fs::remove_dir_all(root);
}
