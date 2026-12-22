//! Pattern: Null Object (per operating system) - may this process decode a model file it did not write?
//!
//! The glTF decoder is foreign code that parses files from the outside. Where the engine runs in the confined runner process
//! (split mode, Linux) the decoder is held by the confinement; where it cannot (no split mode: Windows, macOS) an untrusted model
//! is NOT parsed in the process of the person's program instead. The refusal is the typed `unsupported`, said out loud
//! (A4 W2 / A1 22.12.2026). When a second OS difference appears here it goes behind the `OsBackend` trait, not into more `cfg`.

use fs_interfaces::module::Refusal;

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
    use fs_interfaces::object::Keyed;

    /// A4 W2/W3: where there is no confinement for the decoder a model is refused as `unsupported`, nothing is parsed.
    #[test]
    fn models_are_refused_where_the_decoder_cannot_be_confined() {
        let refused = super::may_decode_models().expect_err("refused here");
        assert_eq!(refused.kind().key(), "unsupported");
    }
}
