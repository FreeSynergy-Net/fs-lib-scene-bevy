//! Pattern: Null Object (per operating system) - may this process decode a model file it did not write?
//!
//! The glTF decoder is foreign code that parses files from the outside. TODAY this is a stop-gap decided by the operating system,
//! not by the real state: where split mode exists (Linux) the check passes, where it does not (Windows, macOS) an untrusted model
//! is refused as the typed `unsupported`, so nothing is parsed in the process of the person's program there.
//!
//! NOT true yet, and said here so nobody reads it as a guarantee: on Linux a model shown by an engine that runs IN the program's
//! process (bundled mode) is decoded unconfined too, because the runner has no model source yet. The card T1 (A1, before the first
//! runner tag) replaces this file's decision by the actual state: the engine is built either as the confined runner (decode) or as
//! the bundled engine (only shipped, trusted models, else refused), the same on every OS, which also removes the `cfg` pair. When a
//! second OS difference appears it goes behind the `OsBackend` trait.

use fs_kernel_interfaces::module::Refusal;

/// Whether this system may decode model files in this process.
///
/// # Errors
/// `unsupported` where no confinement for the decoder exists.
#[cfg(target_os = "linux")]
#[allow(clippy::result_large_err, clippy::unnecessary_wraps)]
pub(crate) fn may_decode_models() -> Result<(), Refusal> {
    Ok(())
}

/// Where no confinement for the decoder exists: models are refused, nothing is parsed.
///
/// # Errors
/// Always `unsupported` here.
#[cfg(not(target_os = "linux"))]
#[allow(clippy::result_large_err)]
pub(crate) fn may_decode_models() -> Result<(), Refusal> {
    Err(fs_kernel_scene_stage::refuse::unsupported(
        "models: split mode is Linux only; this system refuses untrusted models",
    ))
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use fs_kernel_interfaces::object::Keyed;

    /// A4 W2/W3: where there is no confinement for the decoder a model is refused as `unsupported`, nothing is parsed.
    #[test]
    fn models_are_refused_where_the_decoder_cannot_be_confined() {
        let refused = super::may_decode_models().expect_err("refused here");
        assert_eq!(refused.kind().key(), "unsupported");
    }
}
