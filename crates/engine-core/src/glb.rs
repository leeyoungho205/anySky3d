//! glTF 2.0 바이너리(GLB) 저장. Blender, Windows 3D 뷰어 등에서 열린다.

use crate::mesh::Mesh;
use crate::scene::Scene;
use serde_json::{json, Value};

#[derive(Default)]
struct Bin {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Bin {
    fn view(&mut self, bytes: impl Iterator<Item = u8>, target: Option<u32>) -> usize {
        let start = self.data.len();
        self.data.extend(bytes);
        let mut v = json!({ "buffer": 0, "byteOffset": start, "byteLength": self.data.len() - start });
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        while self.data.len() % 4 != 0 {
            self.data.push(0);
        }
        self.views.push(v);
        self.views.len() - 1
    }

    fn floats<const N: usize>(&mut self, rows: &[[f32; N]], bounds: bool) -> usize {
        let view = self.view(rows.iter().flatten().flat_map(|v| v.to_le_bytes()), Some(34962));
        let kind = ["", "SCALAR", "VEC2", "VEC3", "VEC4"][N];
        let mut a = json!({ "bufferView": view, "componentType": 5126, "count": rows.len(), "type": kind });
        if bounds {
            let fold = |init: f32, f: fn(f32, f32) -> f32| -> Vec<f32> {
                (0..N).map(|i| rows.iter().map(|r| r[i]).fold(init, f)).collect()
            };
            a["min"] = json!(fold(f32::MAX, f32::min));
            a["max"] = json!(fold(f32::MIN, f32::max));
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    fn mesh(&mut self, name: &str, m: &Mesh, material: usize, textured: bool) -> Value {
        let pos: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.pos).collect();
        let nrm: Vec<[f32; 3]> = m
            .vertices
            .iter()
            .map(|v| {
                let n: [f32; 3] = std::array::from_fn(|i| v.nrm[i] as f32);
                let l = n.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-6);
                n.map(|c| c / l)
            })
            .collect();
        let mut attrs = json!({ "POSITION": self.floats(&pos, true), "NORMAL": self.floats(&nrm, false) });
        if textured {
            let uv: Vec<[f32; 2]> = m.vertices.iter().map(|v| v.uv).collect();
            attrs["TEXCOORD_0"] = json!(self.floats(&uv, false));
        }
        let view = self.view(m.indices.iter().flat_map(|i| i.to_le_bytes()), Some(34963));
        self.accessors.push(
            json!({ "bufferView": view, "componentType": 5125, "count": m.indices.len(), "type": "SCALAR" }),
        );
        let idx = self.accessors.len() - 1;
        json!({ "name": name, "primitives": [{ "attributes": attrs, "indices": idx, "material": material }] })
    }
}

/// `ground_png`가 비어 있으면 땅을 단색으로 저장한다.
pub fn export(scene: &Scene, ground_png: &[u8]) -> Vec<u8> {
    let mut bin = Bin::default();
    let textured = !ground_png.is_empty();
    let terrain = scene.terrain.mesh();
    let mut meshes = vec![bin.mesh("terrain", &terrain, 0, textured)];
    let mut nodes = vec![json!({ "mesh": 0, "name": "terrain" })];
    let buildings = scene.building_mesh();
    if !buildings.indices.is_empty() {
        meshes.push(bin.mesh("buildings", &buildings, 1, false));
        nodes.push(json!({ "mesh": 1, "name": "buildings" }));
    }
    let mut ground = json!({
        "name": "ground",
        "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 1.0 }
    });
    let mut doc = json!({
        "asset": {
            "version": "2.0",
            "generator": "anySky3d engine-core",
            "copyright": "© OpenStreetMap contributors (ODbL), OpenMapTiles, OpenFreeMap; Terrain: Mapzen / AWS Open Data"
        },
        "scene": 0,
        "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
        "extras": { "lat": scene.frame.lat0, "lon": scene.frame.lon0, "unit": "m", "up": "+Y", "north": "-Z" }
    });
    if textured {
        let v = bin.view(ground_png.iter().copied(), None);
        doc["images"] = json!([{ "bufferView": v, "mimeType": "image/png" }]);
        doc["samplers"] = json!([{ "wrapS": 33071, "wrapT": 33071 }]);
        doc["textures"] = json!([{ "source": 0, "sampler": 0 }]);
        ground["pbrMetallicRoughness"]["baseColorTexture"] = json!({ "index": 0 });
    } else {
        ground["pbrMetallicRoughness"]["baseColorFactor"] = json!([0.8, 0.8, 0.76, 1.0]);
    }
    doc["materials"] = json!([ground, {
        "name": "building",
        "pbrMetallicRoughness": { "baseColorFactor": [0.86, 0.85, 0.82, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.9 }
    }]);
    if buildings.indices.is_empty() {
        doc["materials"].as_array_mut().unwrap().pop();
    }
    doc["meshes"] = json!(meshes);
    doc["nodes"] = json!(nodes);
    doc["buffers"] = json!([{ "byteLength": bin.data.len() }]);
    doc["bufferViews"] = json!(bin.views);
    doc["accessors"] = json!(bin.accessors);

    let mut text = doc.to_string().into_bytes();
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + bin.data.len();
    let mut out = Vec::with_capacity(total);
    for v in [0x4654_6C67u32, 2, total as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(v.to_le_bytes());
    }
    out.extend(text);
    for v in [bin.data.len() as u32, 0x004E_4942] {
        out.extend(v.to_le_bytes());
    }
    out.extend(bin.data);
    out
}
