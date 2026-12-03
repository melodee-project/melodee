//! Disposable storage write-failure fixture.
//!
//! Invoked by the integration suite under a small `RLIMIT_FSIZE`, or with a
//! fault mode that aborts mid-publication. It attempts one atomic publication and
//! exits non-zero when the operating system rejects the write.
//!
//! Modes (second argument):
//! * `publish` (default): publish and exit 0;
//! * `abort-staged`: abort while the staging file is being written, leaving only
//!   an interrupted staging object (never a visible object);
//! * `abort-after-publish`: publish and abort immediately after the rename, so
//!   the accepted object is complete and a restarted process can reuse it.

use std::fmt::Write as _;

use melodee_api::storage::{MediaFormat, Volume, VolumeStatus};
use melodee_domain::public_id::PublicId;
use sha2::{Digest, Sha256};

/// A reader that supplies bounded bytes and then aborts the process, simulating
/// an abrupt termination while the staging file is still open.
struct AbortMidStream {
    remaining: usize,
}

impl std::io::Read for AbortMidStream {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 {
            std::process::abort();
        }
        let chunk = self.remaining.min(buffer.len()).min(512);
        for byte in &mut buffer[..chunk] {
            *byte = 0;
        }
        self.remaining -= chunk;
        Ok(chunk)
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("volume root");
    let mode = args.next().unwrap_or_else(|| "publish".to_owned());
    let registered = args.next();
    let bytes = vec![0_u8; 4096];
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        write!(digest, "{byte:02x}").expect("hex digest");
    }
    // When the caller passes its already-registered volume id, open the existing
    // marker instead of replacing it with a fresh identity.
    let volume = match registered {
        Some(value) => {
            let uuid = sqlx::types::Uuid::parse_str(&value).expect("volume public id");
            Volume::open(
                std::path::Path::new(&root),
                PublicId::<melodee_domain::kind::StorageVolume>::from_uuid(uuid),
                1,
                VolumeStatus::Active,
            )
            .expect("open volume")
        }
        None => Volume::initialise(
            std::path::Path::new(&root),
            PublicId::<melodee_domain::kind::StorageVolume>::generate(),
        )
        .expect("initialise volume"),
    };
    if mode == "abort-staged" {
        let _ = volume.publish(
            volume.owner_epoch(),
            &digest,
            MediaFormat::Mp3,
            AbortMidStream { remaining: 4096 },
        );
        std::process::exit(3);
    }
    match volume.publish(
        volume.owner_epoch(),
        &digest,
        MediaFormat::Mp3,
        bytes.as_slice(),
    ) {
        Ok(_) if mode == "abort-after-publish" => std::process::abort(),
        Ok(_) => std::process::exit(0),
        Err(error) => {
            eprintln!("{}", error.reason_code());
            std::process::exit(2);
        }
    }
}
