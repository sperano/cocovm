//! Builds binary glTF files for the 3D tests.

use serde_json::{Value, json};

const GLB_VERSION: u32 = 2;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;
const GLB_HEADER_LEN: usize = 12;
const CHUNK_HEADER_LEN: usize = 8;
/// glTF `componentType` FLOAT.
pub const FLOAT: u32 = 5126;
/// glTF `componentType` UNSIGNED_INT.
pub const UNSIGNED_INT: u32 = 5125;

/// A binary glTF with `json` and an optional binary chunk.
pub fn glb(json: &Value, bin: &[u8]) -> Vec<u8> {
    let mut text = serde_json::to_vec(json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let bin_chunk = if bin.is_empty() {
        0
    } else {
        CHUNK_HEADER_LEN + bin.len()
    };
    let total = GLB_HEADER_LEN + CHUNK_HEADER_LEN + text.len() + bin_chunk;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    for word in [GLB_VERSION, total as u32, text.len() as u32, JSON_CHUNK] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&text);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&BIN_CHUNK.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    out
}

/// Collects a GLB's binary chunk, buffer views and accessors.
#[derive(Default)]
pub struct Bin {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    /// Bytes the buffer declares past the end of the binary chunk.
    past_chunk: usize,
}

impl Bin {
    /// Appends `data` as a buffer view; returns its index.
    pub fn view(&mut self, data: &[u8]) -> usize {
        assert_eq!(self.past_chunk, 0, "add in-chunk views first");
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let offset = self.bytes.len();
        self.bytes.extend_from_slice(data);
        let view = json!({ "buffer": 0, "byteOffset": offset, "byteLength": data.len() });
        self.views.push(view);
        self.views.len() - 1
    }

    /// Appends float `items` of glTF `kind` (`"VEC3"`, …, `N` floats
    /// each) as an accessor; returns its index.
    pub fn floats<const N: usize>(&mut self, kind: &str, items: &[[f32; N]]) -> usize {
        let data: Vec<u8> = items
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let view = self.view(&data);
        let mut accessor = json!({ "bufferView": view, "componentType": FLOAT, "count": items.len(), "type": kind });
        if kind == "VEC3" {
            // glTF requires the bounds of positions.
            let bound = |pick: fn(f32, f32) -> f32| -> Vec<f32> {
                (0..N)
                    .map(|axis| {
                        items
                            .iter()
                            .map(|item| item[axis])
                            .reduce(pick)
                            .unwrap_or(0.0)
                    })
                    .collect()
            };
            accessor["min"] = json!(bound(f32::min));
            accessor["max"] = json!(bound(f32::max));
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    /// Appends a float accessor of `count` items of glTF `kind` (`N`
    /// floats each) on a view the buffer declares past the end of the
    /// binary chunk; returns its index.
    pub fn floats_past_chunk<const N: usize>(&mut self, kind: &str, count: usize) -> usize {
        let len = count * N * size_of::<f32>();
        let offset = self.chunk_len() + self.past_chunk;
        self.past_chunk += len;
        self.views
            .push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": len }));
        self.accessors.push(json!({
            "bufferView": self.views.len() - 1, "componentType": FLOAT, "count": count, "type": kind
        }));
        self.accessors.len() - 1
    }

    /// The binary chunk's length, padded as [`glb`] pads it.
    fn chunk_len(&self) -> usize {
        self.bytes.len().next_multiple_of(4)
    }

    /// Appends `indices` as a scalar accessor; returns its index.
    pub fn indices(&mut self, indices: &[u32]) -> usize {
        let data: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let view = self.view(&data);
        self.accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_INT, "count": indices.len(), "type": "SCALAR"
        }));
        self.accessors.len() - 1
    }

    /// The GLB of `doc` with this binary chunk, its views and accessors.
    pub fn finish(self, mut doc: Value) -> Vec<u8> {
        if !self.bytes.is_empty() {
            let declared = match self.past_chunk {
                0 => self.bytes.len(),
                past => self.chunk_len() + past,
            };
            doc["buffers"] = json!([{ "byteLength": declared }]);
            doc["bufferViews"] = Value::Array(self.views);
            doc["accessors"] = Value::Array(self.accessors);
        }
        glb(&doc, &self.bytes)
    }
}

/// `rgba` (`width`×`height`, four bytes a pixel) encoded as PNG.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec()).unwrap();
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
