//! # Model
//!
//! Reads a 3D model from a binary glTF file (.glb).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/model.rs` | Scene | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Model`] | struct | the nodes, the corners and triangles of all parts together, the materials and the pictures |
//! | [`Model::read`] | fn | reads the bytes of a file |
//!
//! ## Design
//!
//! Only what the scenes need is read: one buffer inside the file, triangles, plain
//! colours and pictures of colour and of roughness and metal. A file is not trusted:
//! every place and count is checked against the file before it is used, and a file
//! that breaks the rules is refused with a reason.
//!
//! A material may name a finish in its `extras`: `sheet`, `tiles`,
//! `black-tiles`, `ground` or `paved`, which the shader draws with more detail than the pictures hold.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::math::{cross, place, sub, unit, Mat, Vec3};
use serde_json::Value;

/// Extensions a file may need: they change only how a surface looks.
const READ: [&str; 3] = [
    "KHR_materials_unlit",
    "KHR_materials_specular",
    "KHR_materials_ior",
];
/// Most nodes a model may have.
const MAX_NODES: usize = 4_096;
/// Most pairs of pictures (colour; roughness and metal) a model may use.
pub(crate) const MAX_SKINS: usize = 3;
/// Most points along a picture's side.
const MAX_SIDE: u32 = 8_192;
/// Bytes of one corner on the graphics card: place, normal, picture place, part and material.
pub(crate) const CORNER: usize = 40;

/// One node of the tree.
#[derive(Debug)]
pub(crate) struct Node {
    /// Its name.
    pub(crate) name: String,
    /// The node it hangs on.
    pub(crate) parent: Option<usize>,
    /// Its place on the parent as the file has it.
    pub(crate) local: Mat,
}

/// A model, ready for the graphics card.
#[derive(Debug)]
pub(crate) struct Model {
    /// The nodes in the file's order.
    pub(crate) nodes: Vec<Node>,
    /// The nodes with every parent before its children.
    pub(crate) order: Vec<usize>,
    /// The corners, [`CORNER`] bytes each.
    pub(crate) corners: Vec<u8>,
    /// The parts that are ground, and how far each reaches, m.
    pub(crate) grounds: Vec<(usize, f32)>,
    /// Three corners for each triangle.
    pub(crate) triangles: Vec<u32>,
    /// Colour (3), how far it reaches if it is ground, then metal, roughness, skin (0 none) and finish.
    pub(crate) materials: Vec<[f32; 8]>,
    /// Colour, then roughness and metal, of each skin.
    pub(crate) skins: Vec<[image::RgbaImage; 2]>,
}

/// A whole number in the file; absent is 0.
fn whole(value: &Value) -> usize {
    value
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(0)
}
/// The items of a list; absent is none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
/// `N` numbers, or `other`.
#[allow(clippy::cast_possible_truncation)]
fn numbers<const N: usize>(value: &Value, other: [f32; N]) -> [f32; N] {
    let items = list(value);
    std::array::from_fn(|i| {
        items
            .get(i)
            .and_then(Value::as_f64)
            .map_or(other[i], |v| v as f32)
    })
}
/// A number, or `other`.
#[allow(clippy::cast_possible_truncation)]
fn number(value: &Value, other: f32) -> f32 {
    value.as_f64().map_or(other, |v| v as f32)
}

/// A list in the file's bytes, whose items may lie apart.
struct Items<'a> {
    /// From the first item on.
    bytes: &'a [u8],
    /// Bytes of an item.
    size: usize,
    /// Bytes from one item to the next.
    stride: usize,
    /// How many there are.
    count: usize,
}

impl<'a> Items<'a> {
    /// The item `index`, which must be below `count`.
    fn at(&self, index: usize) -> &'a [u8] {
        &self.bytes[index * self.stride..][..self.size]
    }
    /// The item `index` as three numbers.
    fn three(&self, index: usize) -> Vec3 {
        let item = self.at(index).as_chunks::<4>().0;
        std::array::from_fn(|k| f32::from_le_bytes(item[k]))
    }
}

/// The file's description and its bytes.
struct File<'a> {
    /// The description.
    json: Value,
    /// The numbers and pictures.
    bin: &'a [u8],
}

impl<'a> File<'a> {
    /// Splits the file into its two parts.
    fn open(bytes: &'a [u8]) -> Result<Self, String> {
        let word = |at: usize| {
            bytes
                .get(at..at + 4)
                .and_then(|b| b.try_into().ok())
                .map(u32::from_le_bytes)
        };
        if bytes.get(..4) != Some(b"glTF") || word(4) != Some(2) {
            return Err("it is not a binary glTF 2 file (.glb)".to_owned());
        }
        let short = || "it ends too early".to_owned();
        let length = word(12).ok_or_else(short)? as usize;
        let end = 20_usize.checked_add(length).ok_or_else(short)?;
        let json = serde_json::from_slice(bytes.get(20..end).ok_or_else(short)?)
            .map_err(|error| format!("its description cannot be read: {error}"))?;
        let bin = bytes.get(end.saturating_add(8)..).unwrap_or(&[]);
        let file = Self { json, bin };
        file.plain()?;
        Ok(file)
    }

    /// Refuses a file that says it cannot be read without an extension.
    fn plain(&self) -> Result<(), String> {
        let needed = list(&self.json["extensionsRequired"])
            .iter()
            .filter_map(Value::as_str)
            .find(|name| !READ.contains(name));
        match needed {
            None => Ok(()),
            Some(name) if name.contains("compression") || name.contains("quantization") => Err(
                format!("it is compressed ({name}); export the model without compression"),
            ),
            Some(name) => Err(format!("it needs {name}, which is not read")),
        }
    }

    /// The bytes of a view.
    fn view(&self, index: usize) -> Result<&'a [u8], String> {
        let view = &self.json["bufferViews"][index];
        let start = whole(&view["byteOffset"]);
        start
            .checked_add(whole(&view["byteLength"]))
            .and_then(|end| self.bin.get(start..end))
            .ok_or_else(|| "it points past its end".to_owned())
    }

    /// The items of an accessor, `size` bytes each for one of its component types.
    fn items(
        &self,
        accessor: &Value,
        kind: &str,
        size: impl Fn(u64) -> Option<usize>,
    ) -> Result<Items<'a>, String> {
        let item = &self.json["accessors"][whole(accessor)];
        if item["type"] != kind || item["sparse"].is_object() {
            return Err(format!("a list that should hold {kind} does not"));
        }
        let size = item["componentType"]
            .as_u64()
            .and_then(size)
            .ok_or("a list holds a kind of number that is not read")?;
        let index = whole(&item["bufferView"]);
        let stride = match whole(&self.json["bufferViews"][index]["byteStride"]) {
            0 => size,
            stride if stride < size => return Err("the items of a list overlap".to_owned()),
            stride => stride,
        };
        let count = whole(&item["count"]);
        let bytes = self
            .view(index)?
            .get(whole(&item["byteOffset"])..)
            .unwrap_or(&[]);
        // The last item ends without the gap to a next one.
        let length = match count {
            0 => Some(0),
            _ => (count - 1)
                .checked_mul(stride)
                .and_then(|n| n.checked_add(size)),
        };
        if length.is_none_or(|length| length > bytes.len()) {
            return Err("a list points past the end of the file".to_owned());
        }
        Ok(Items {
            bytes,
            size,
            stride,
            count,
        })
    }

    /// A picture.
    fn picture(&self, texture: &Value) -> Result<Option<image::RgbaImage>, String> {
        let Some(index) = texture["index"].as_u64() else {
            return Ok(None);
        };
        let source =
            whole(&self.json["textures"][usize::try_from(index).unwrap_or(usize::MAX)]["source"]);
        let bytes = self.view(whole(&self.json["images"][source]["bufferView"]))?;
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| error.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        reader.limits(limits);
        reader
            .decode()
            .map(|picture| Some(picture.to_rgba8()))
            .map_err(|error| format!("a picture cannot be read: {error}"))
    }

    /// The nodes, and their order from the top of the tree down.
    fn nodes(&self) -> Result<(Vec<Node>, Vec<usize>), String> {
        let all = list(&self.json["nodes"]);
        if all.is_empty() || all.len() > MAX_NODES {
            return Err(format!(
                "it has {} parts; 1 to {MAX_NODES} are read",
                all.len()
            ));
        }
        let mut nodes: Vec<Node> = all
            .iter()
            .map(|n| {
                let [x, y, z, w] = numbers(&n["rotation"], [0.0, 0.0, 0.0, 1.0]);
                let placed = place(
                    numbers(&n["translation"], [0.0; 3]),
                    [w, x, y, z],
                    numbers(&n["scale"], [1.0; 3]),
                );
                Node {
                    name: n["name"].as_str().unwrap_or("").to_owned(),
                    parent: None,
                    // A file says where a node is in one of two ways.
                    local: numbers(&n["matrix"], placed),
                }
            })
            .collect();
        let mut seen = vec![false; nodes.len()];
        let mut order = Vec::with_capacity(nodes.len());
        let mut waiting: Vec<(usize, Option<usize>)> =
            list(&self.json["scenes"][whole(&self.json["scene"])]["nodes"])
                .iter()
                .map(|n| (whole(n), None))
                .collect();
        while let Some((index, parent)) = waiting.pop() {
            if seen.get(index) != Some(&false) {
                return Err("its tree of parts is broken".to_owned());
            }
            seen[index] = true;
            nodes[index].parent = parent;
            order.push(index);
            waiting.extend(
                list(&all[index]["children"])
                    .iter()
                    .map(|n| (whole(n), Some(index))),
            );
        }
        Ok((nodes, order))
    }
}

impl Model {
    /// Reads the bytes of a `.glb` file.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, String> {
        let file = File::open(bytes)?;
        let (nodes, order) = file.nodes()?;
        let (materials, skins) = materials(&file)?;
        let mut model = Self {
            nodes,
            order,
            corners: Vec::new(),
            grounds: Vec::new(),
            triangles: Vec::new(),
            materials,
            skins,
        };
        for (part, node) in list(&file.json["nodes"]).iter().enumerate() {
            if node["mesh"].is_u64() {
                for piece in list(&file.json["meshes"][whole(&node["mesh"])]["primitives"]) {
                    model.add(&file, part, piece)?;
                }
            }
        }
        if model.triangles.is_empty() {
            return Err("it has nothing to draw".to_owned());
        }
        Ok(model)
    }

    /// Adds the triangles of one piece of the node `part`.
    fn add(&mut self, file: &File<'_>, part: usize, piece: &Value) -> Result<(), String> {
        if !matches!(piece["mode"].as_u64(), None | Some(4)) {
            return Err("it holds lines or points; only triangles are read".to_owned());
        }
        let lists = &piece["attributes"];
        let floats = |name: &str, kind: &str, numbers: usize| {
            lists[name]
                .is_u64()
                .then(|| {
                    // 5126 is a 32-bit float.
                    file.items(&lists[name], kind, |c| (c == 5_126).then_some(numbers * 4))
                        .map_err(|error| format!("its {name}: {error}"))
                })
                .transpose()
        };
        let places = floats("POSITION", "VEC3", 3)?.ok_or("a part has no corners")?;
        let normals = floats("NORMAL", "VEC3", 3)?;
        let skin = floats("TEXCOORD_0", "VEC2", 2)?;
        if [&normals, &skin]
            .into_iter()
            .flatten()
            .any(|items| items.count != places.count)
        {
            return Err("a part's lists differ in length".to_owned());
        }
        let short = |_| "it is too large".to_owned();
        let first = u32::try_from(self.corners.len() / CORNER).map_err(short)?;
        let material = whole(&piece["material"]).min(self.materials.len() - 1);
        self.reach(part, material, &places);
        let named = triangles(file, piece, places.count)?;
        let end = [
            u32::try_from(part).map_err(short)?.to_le_bytes(),
            u32::try_from(material).map_err(short)?.to_le_bytes(),
        ]
        .concat();
        let mut corner = |index: usize, normal: &[u8]| {
            self.corners.extend(places.at(index));
            self.corners.extend(normal);
            self.corners
                .extend(skin.as_ref().map_or(&[0; 8][..], |s| s.at(index)));
            self.corners.extend(&end);
        };
        if let Some(normals) = normals {
            for index in 0..places.count {
                corner(index, normals.at(index));
            }
            self.triangles
                .extend(named.as_flattened().iter().map(|index| first + index));
        } else {
            // Without normals every triangle is flat and has corners of its own.
            for triangle in &named {
                let [a, b, c] = triangle.map(|index| places.three(index as usize));
                let normal = unit(cross(sub(b, a), sub(c, a))).map(f32::to_le_bytes);
                for index in triangle {
                    corner(*index as usize, normal.as_flattened());
                }
            }
            let count = u32::try_from(named.len() * 3).map_err(short)?;
            self.triangles.extend(first..first + count);
        }
        Ok(())
    }

    /// Notes how far `places` reach if their material is ground, for its edge to
    /// fade into the Earth.
    fn reach(&mut self, part: usize, material: usize, places: &Items<'_>) {
        let ground = &mut self.materials[material];
        if ground[7] == GROUND {
            for index in 0..places.count {
                let [x, _, z] = places.three(index);
                ground[3] = ground[3].max(x.hypot(z));
            }
            self.grounds.push((part, ground[3]));
        }
    }
}

/// The corners of every triangle of a piece that has `count` corners.
fn triangles(file: &File<'_>, piece: &Value, count: usize) -> Result<Vec<[u32; 3]>, String> {
    let all: Vec<u32> = if piece["indices"].is_u64() {
        // 8, 16 or 32 bits.
        let size = |component| match component {
            5_121 => Some(1),
            5_123 => Some(2),
            5_125 => Some(4),
            _ => None,
        };
        let items = file.items(&piece["indices"], "SCALAR", size)?;
        (0..items.count)
            .map(|index| {
                let mut word = [0; 4];
                word[..items.size].copy_from_slice(items.at(index));
                u32::from_le_bytes(word)
            })
            .collect()
    } else {
        (0..u32::try_from(count).map_err(|_| "it is too large")?).collect()
    };
    if all.iter().any(|index| *index as usize >= count) {
        return Err("a triangle uses a corner that is not there".to_owned());
    }
    Ok(all.as_chunks::<3>().0.to_vec())
}

/// A material's colour and settings, as the shader reads them.
type Surface = [f32; 8];
/// A skin: colour, then roughness and metal.
type Skin = [image::RgbaImage; 2];

/// The finish of open ground, as the shader knows it. Its edge fades into the
/// Earth; that of paved ground stays sharp.
const GROUND: f32 = 4.0;

/// The materials, and the pictures they use.
fn materials(file: &File<'_>) -> Result<(Vec<Surface>, Vec<Skin>), String> {
    let mut used: Vec<(Value, Value)> = Vec::new();
    let mut skins = Vec::new();
    let mut surfaces = Vec::new();
    for m in list(&file.json["materials"]) {
        let p = &m["pbrMetallicRoughness"];
        let color = numbers(&p["baseColorFactor"], [1.0; 4]);
        let pair = (
            p["baseColorTexture"]["index"].clone(),
            p["metallicRoughnessTexture"]["index"].clone(),
        );
        let mut skin = 0;
        if pair.0.is_u64() {
            skin = 1 + if let Some(known) = used.iter().position(|u| *u == pair) {
                known
            } else {
                if used.len() == MAX_SKINS {
                    return Err(format!("it uses more than {MAX_SKINS} sets of pictures"));
                }
                let white = || image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]));
                skins.push([
                    file.picture(&p["baseColorTexture"])?.unwrap_or_else(white),
                    file.picture(&p["metallicRoughnessTexture"])?
                        .unwrap_or_else(white),
                ]);
                used.push(pair);
                used.len() - 1
            };
        }
        let finish = match m["extras"]["finish"].as_str() {
            Some("sheet") => 1.0,
            Some("tiles") => 2.0,
            Some("black-tiles") => 3.0,
            Some("ground") => GROUND,
            Some("paved") => 5.0,
            _ => 0.0,
        };
        surfaces.push([
            color[0],
            color[1],
            color[2],
            1.0,
            number(&p["metallicFactor"], 1.0),
            number(&p["roughnessFactor"], 1.0),
            skin as f32,
            finish,
        ]);
    }
    if surfaces.is_empty() {
        surfaces.push([0.6, 0.6, 0.6, 1.0, 0.0, 0.6, 0.0, 0.0]);
    }
    Ok((surfaces, skins))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A file with one triangle on the node `Arm`, which hangs on `Body`.
    pub(crate) fn tiny() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend(v.to_le_bytes());
        }
        for _ in 0..3 {
            for v in [0.0_f32, 0.0, 1.0] {
                bin.extend(v.to_le_bytes());
            }
        }
        for i in [0_u16, 1, 2, 0] {
            bin.extend(i.to_le_bytes());
        }
        let json = serde_json::json!({
            "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [1]}],
            "nodes": [{"name": "Arm", "mesh": 0, "translation": [0.0, 2.0, 0.0]}, {"name": "Body", "children": [0]}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2}]}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 0, "byteOffset": 36, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 0, "byteOffset": 72, "componentType": 5123, "count": 3, "type": "SCALAR"}],
            "bufferViews": [{"buffer": 0, "byteLength": 80}], "buffers": [{"byteLength": 80}]
        });
        file(&json, &bin)
    }
    /// The tiny file with its description changed.
    fn changed(change: impl Fn(&mut Value)) -> Result<Model, String> {
        let whole = tiny();
        let parts = File::open(&whole).unwrap();
        let mut json = parts.json;
        change(&mut json);
        Model::read(&file(&json, parts.bin))
    }
    /// The two parts as one file.
    fn file(json: &Value, bin: &[u8]) -> Vec<u8> {
        let mut text = json.to_string().into_bytes();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let word = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
        let mut out = b"glTF".to_vec();
        out.extend(word(2));
        out.extend(word(28 + text.len() + bin.len()));
        out.extend(word(text.len()));
        out.extend(b"JSON");
        out.extend(&text);
        out.extend(word(bin.len()));
        out.extend(b"BIN\0");
        out.extend(bin);
        out
    }

    #[test]
    fn a_model_is_read_with_its_tree_and_its_triangles() {
        let model = Model::read(&tiny()).unwrap();
        assert_eq!(model.order, [1, 0], "the parent comes first");
        assert_eq!(model.nodes[0].parent, Some(1));
        assert_eq!(model.triangles, [0, 1, 2]);
        assert_eq!(model.corners.len(), 3 * CORNER);
    }

    #[test]
    fn a_node_placed_by_a_matrix_stands_where_the_other_way_puts_it() {
        let matrix = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 1.0,
        ];
        let model = changed(|json| {
            json["nodes"][0] = serde_json::json!({"name": "Arm", "mesh": 0, "matrix": matrix});
        });
        let same = Model::read(&tiny()).unwrap();
        let bits = |model: &Model| model.nodes[0].local.map(f32::to_bits);
        assert_eq!(bits(&model.unwrap()), bits(&same));
    }

    #[test]
    fn the_ways_other_programs_write_corners_are_read_alike() {
        let same = Model::read(&tiny()).unwrap();
        let bare = changed(|json| {
            let piece = &mut json["meshes"][0]["primitives"][0];
            piece["attributes"] = serde_json::json!({"POSITION": 0});
        })
        .unwrap();
        assert_eq!(bare.corners, same.corners, "a flat triangle's normal");
        assert_eq!(bare.triangles, same.triangles);
        let unlisted = changed(|json| {
            json["meshes"][0]["primitives"][0] =
                serde_json::json!({"attributes": {"POSITION": 0, "NORMAL": 1}});
        })
        .unwrap();
        assert_eq!(unlisted.triangles, same.triangles);
        let bytes = changed(|json| {
            // The bytes 0, 0, 1 of the list 0, 1, 2 in 16 bits.
            json["accessors"][2]["componentType"] = 5_121.into();
        })
        .unwrap();
        assert_eq!(bytes.triangles, [0, 0, 1]);
        let apart = changed(|json| {
            // Corners 24 bytes apart: the first, the third, then the second normal.
            json["bufferViews"][0]["byteStride"] = 24.into();
            json["accessors"][1]["byteOffset"] = 12.into();
            let view = serde_json::json!({"buffer": 0, "byteOffset": 72, "byteLength": 8});
            json["bufferViews"].as_array_mut().unwrap().push(view);
            json["accessors"][2]["bufferView"] = 1.into();
            json["accessors"][2]["byteOffset"] = 0.into();
        })
        .unwrap();
        let number = |at: usize| f32::from_le_bytes(apart.corners[at..at + 4].try_into().unwrap());
        assert!((number(CORNER + 4) - 1.0).abs() < 1e-6, "the third place");
        assert!(
            (number(12) - 1.0).abs() < 1e-6,
            "the second place as a normal"
        );
    }

    #[test]
    fn a_compressed_model_is_refused_with_what_to_do() {
        let reason = changed(|json| {
            json["extensionsRequired"] = serde_json::json!(["KHR_draco_mesh_compression"]);
        })
        .unwrap_err();
        assert!(reason.contains("without compression"), "{reason}");
    }

    #[test]
    fn a_file_cut_short_or_changed_is_refused_and_never_stops_the_program() {
        let whole = tiny();
        for length in 0..whole.len() - 8 {
            assert!(Model::read(&whole[..length]).is_err(), "{length} bytes");
        }
        // Any one byte changed: an answer of either kind, but an answer.
        for at in 0..whole.len() {
            for flip in [1, 16, 255] {
                let mut changed = whole.clone();
                changed[at] ^= flip;
                let _ = Model::read(&changed);
            }
        }
    }
}
