//! Format des modèles 3D convertis par `tools/assetc` et chargés par le client.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct MVert {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub uv: [f32; 2],
    /// Os qui déplacent le sommet, et leur poids (somme = 255).
    pub joints: [u8; 4],
    pub weights: [u8; 4],
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Joint {
    pub name: String,
    /// Indice de l'os parent (toujours plus petit que le sien), ou -1.
    pub parent: i32,
    /// Transformation fixe appliquée avant celle de l'os (nœuds parents non animés).
    pub pre: [f32; 16],
    pub t: [f32; 3],
    pub r: [f32; 4],
    pub s: [f32; 3],
    pub inv_bind: [f32; 16],
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Key {
    pub t: [f32; 3],
    pub r: [f32; 4],
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Clip {
    pub name: String,
    pub fps: f32,
    /// Une pose par image : la transformation locale de chaque os.
    pub frames: Vec<Vec<Key>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ModelFile {
    pub verts: Vec<MVert>,
    pub indices: Vec<u32>,
    /// Texture de couleur carrée, au format PNG.
    pub tex_size: u32,
    pub png: Vec<u8>,
    pub joints: Vec<Joint>,
    pub clips: Vec<Clip>,
}

impl ModelFile {
    pub fn decode(bytes: &[u8]) -> Option<ModelFile> {
        bincode::deserialize(bytes).ok()
    }
    pub fn encode(&self) -> Vec<u8> {
        bincode::serialize(self).unwrap_or_default()
    }
}
