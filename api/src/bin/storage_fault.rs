//! Disposable storage write-failure fixture.
//!
//! Invoked by the integration suite under a small `RLIMIT_FSIZE`; it attempts one
//! atomic publication and exits non-zero when the operating system rejects the
//! write.

use std::fmt::Write as _;

use melodee_api::storage::{MediaFormat, Volume};
use melodee_domain::public_id::PublicId;
use sha2::{Digest, Sha256};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("volume root");
    let bytes = vec![0_u8; 4096];
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        write!(digest, "{byte:02x}").expect("hex digest");
    }
    let volume = Volume::initialise(
        std::path::Path::new(&root),
        PublicId::<melodee_domain::kind::StorageVolume>::generate(),
    )
    .expect("initialise volume");
    match volume.publish(
        volume.owner_epoch(),
        &digest,
        MediaFormat::Mp3,
        bytes.as_slice(),
    ) {
        Ok(_) => std::process::exit(0),
        Err(error) => {
            eprintln!("{}", error.reason_code());
            std::process::exit(2);
        }
    }
}
