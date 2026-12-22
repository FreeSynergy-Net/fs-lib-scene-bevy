//! Pattern: Guard – the gate every model file passes BEFORE the decoder sees it. A model is untrusted input: its container,
//! its JSON part and its counts are bounded here, and it may name no file, no address and no other source (K1, K2).
//!
//! The limits are data ([`ModelLimits`]): the defaults are what a person normally needs, a setting may tighten them, and the
//! floors below are the most any setting can allow (CLAUDE.md §7a.10: stricter yes, weaker never). The refusal says a reason
//! WORD, never a sentence, and never echoes the file's own text.

use serde_json::Value;

/// Floors: the most a setting may allow.
pub(crate) mod floor {
    pub(crate) const FILE: usize = 64 * 1024 * 1024;
    pub(crate) const JSON: usize = 16 * 1024 * 1024;
    pub(crate) const NODES: usize = 100_000;
    pub(crate) const VERTICES: u64 = 50_000_000;
    pub(crate) const IMAGES: usize = 1024;
}

const GLB_MAGIC: &[u8; 4] = b"glTF";
const CHUNK_JSON: u32 = 0x4E4F_534A;
const HEAD: usize = 12;
const CHUNK_HEAD: usize = 8;

/// Pattern: Value Object – what one model file may be. Built from data; [`ModelLimits::tightened`] holds every value to its floor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelLimits {
    /// The largest file, in bytes.
    pub file: usize,
    /// The largest JSON part, in bytes.
    pub json: usize,
    /// The most nodes.
    pub nodes: usize,
    /// The most elements over all accessors (vertices, indices, keys).
    pub vertices: u64,
    /// The most images.
    pub images: usize,
    /// The glTF extensions the file may REQUIRE (a file that requires another one cannot be shown right: refused).
    pub extensions: Vec<String>,
}

impl Default for ModelLimits {
    fn default() -> Self {
        Self {
            file: 32 * 1024 * 1024,
            json: 4 * 1024 * 1024,
            nodes: 20_000,
            vertices: 20_000_000,
            images: 256,
            extensions: [
                "KHR_materials_unlit",
                "KHR_materials_emissive_strength",
                "KHR_texture_transform",
                "KHR_mesh_quantization",
                "KHR_lights_punctual",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

impl ModelLimits {
    /// The same limits with every number held to its floor.
    #[must_use]
    pub fn tightened(mut self) -> Self {
        self.file = self.file.min(floor::FILE);
        self.json = self.json.min(floor::JSON);
        self.nodes = self.nodes.min(floor::NODES);
        self.vertices = self.vertices.min(floor::VERTICES);
        self.images = self.images.min(floor::IMAGES);
        self
    }
}

/// Why a model file is refused: a word, never the file's own text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    TooLarge,
    NotGlb,
    Cut,
    JsonTooLarge,
    NotJson,
    External,
    Extension,
    TooMany,
}

impl Fault {
    /// The reason word.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::TooLarge => "model-too-large",
            Self::NotGlb => "model-not-glb",
            Self::Cut => "model-cut",
            Self::JsonTooLarge => "model-json-too-large",
            Self::NotJson => "model-not-json",
            Self::External => "model-names-an-outside-source",
            Self::Extension => "model-needs-an-extension-we-do-not-read",
            Self::TooMany => "model-too-many-parts",
        }
    }
}

/// Check one glTF binary against `limits`.
pub(crate) fn inspect(bytes: &[u8], limits: &ModelLimits) -> Result<(), Fault> {
    if bytes.len() > limits.file {
        return Err(Fault::TooLarge);
    }
    let head = bytes.get(..HEAD + CHUNK_HEAD).ok_or(Fault::NotGlb)?;
    if &head[..4] != GLB_MAGIC || word(head, 4) != 2 {
        return Err(Fault::NotGlb);
    }
    if usize::try_from(word(head, 8)) != Ok(bytes.len()) {
        return Err(Fault::Cut);
    }
    let size = usize::try_from(word(head, HEAD)).map_err(|_| Fault::Cut)?;
    if word(head, HEAD + 4) != CHUNK_JSON {
        return Err(Fault::NotGlb);
    }
    if size > limits.json {
        return Err(Fault::JsonTooLarge);
    }
    let from = HEAD + CHUNK_HEAD;
    let json = bytes.get(from..from + size).ok_or(Fault::Cut)?;
    let json: Value = serde_json::from_slice(json).map_err(|_| Fault::NotJson)?;
    judge(&json, limits)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn list<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn judge(json: &Value, limits: &ModelLimits) -> Result<(), Fault> {
    // Buffers and images live inside the file; a `uri` (a path, `../`, `file:`, `data:`, an address, another source) is no way in.
    if list(json, "buffers")
        .iter()
        .chain(list(json, "images"))
        .any(|part| part.get("uri").is_some())
    {
        return Err(Fault::External);
    }
    if list(json, "buffers").len() > 1 {
        return Err(Fault::External);
    }
    for needed in list(json, "extensionsRequired") {
        let name = needed.as_str().ok_or(Fault::Extension)?;
        if !limits.extensions.iter().any(|ok| ok == name) {
            return Err(Fault::Extension);
        }
    }
    if list(json, "nodes").len() > limits.nodes || list(json, "images").len() > limits.images {
        return Err(Fault::TooMany);
    }
    let elements = list(json, "accessors")
        .iter()
        .try_fold(0u64, |sum, one| {
            sum.checked_add(one.get("count").and_then(Value::as_u64)?)
        })
        .ok_or(Fault::TooMany)?;
    if elements > limits.vertices {
        return Err(Fault::TooMany);
    }
    Ok(())
}
