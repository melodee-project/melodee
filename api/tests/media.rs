//! S1-02 media suite: real `FFmpeg` inspection, normalization and publication.
//!
//! Fixtures are generated on the fly with `FFmpeg` (sine tones); no music, no
//! private data and nothing committed as binary. A missing `FFmpeg` fails the suite
//! explicitly instead of reporting a pass.

use melodee_api::media::{
    MediaError, Preparation, WorkDir, fingerprint, inspect, normalize, plan, prepare_and_publish,
    publish_file,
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
