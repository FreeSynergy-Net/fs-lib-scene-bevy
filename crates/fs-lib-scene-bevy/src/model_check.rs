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
    pub(crate) const READ: u64 = 1024 * 1024 * 1024;
    pub(crate) const MESHES: usize = 10_000;
    pub(crate) const PRIMITIVES: usize = 50_000;
    pub(crate) const MATERIALS: usize = 10_000;
    pub(crate) const TEXTURES: usize = 10_000;
    pub(crate) const PIXELS: u64 = 256 * 1024 * 1024;
}

const GLB_MAGIC: &[u8; 4] = b"glTF";
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;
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
    /// The most bytes the decoder is asked to read from accessors, every REFERENCE counted (a mesh that is used twice reads twice).
    pub read: u64,
    /// The most meshes.
    pub meshes: usize,
    /// The most primitives.
    pub primitives: usize,
    /// The most materials.
    pub materials: usize,
    /// The most textures (a picture is unpacked again for every texture that names it).
    pub textures: usize,
    /// The most pixels over all TEXTURES (width x height of the picture each one names, read from the headers).
    pub pixels: u64,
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
            read: 256 * 1024 * 1024,
            meshes: 2_000,
            primitives: 10_000,
            materials: 2_000,
            textures: 512,
            pixels: 64 * 1024 * 1024,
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
        self.read = self.read.min(floor::READ);
        self.meshes = self.meshes.min(floor::MESHES);
        self.primitives = self.primitives.min(floor::PRIMITIVES);
        self.materials = self.materials.min(floor::MATERIALS);
        self.textures = self.textures.min(floor::TEXTURES);
        self.pixels = self.pixels.min(floor::PIXELS);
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
    Image,
    Range,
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
            Self::Image => "model-picture-not-allowed",
            Self::Range => "model-part-outside-the-file",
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
    let after = from + size;
    let bin = match bytes.get(after..after + CHUNK_HEAD) {
        Some(head) if word(head, 4) == CHUNK_BIN => {
            let length = usize::try_from(word(head, 0)).map_err(|_| Fault::Cut)?;
            bytes
                .get(after + CHUNK_HEAD..after + CHUNK_HEAD + length)
                .ok_or(Fault::Cut)?
        }
        _ => &[],
    };
    crate::model_judge::judge(&json, bin, limits)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
