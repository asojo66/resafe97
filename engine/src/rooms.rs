//! Tables of each room, exported from the original Lingo (tools/export_rooms.py).
//! The game does not use them (it runs the `initSceneRxx`): the tools need them to find paths and run checks.
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize, Clone, Debug)]
pub struct Action {
    pub script: Option<String>,
    pub filename: Option<String>,
    pub node: Option<u32>,
    pub hpan: Option<f32>,
    pub vpan: Option<f32>,
    pub zoom: Option<f32>,
    pub sound: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Room {
    pub ambient: Option<String>,
    pub sign: Option<String>,
    pub ambient_exceptions: BTreeMap<String, String>,
    pub sign_exceptions: Vec<String>,
    pub hotspots: BTreeMap<String, Action>,
}

/// Reads `rooms.json` from the data folder.
pub fn load(data: &std::path::Path) -> Result<BTreeMap<String, Room>, String> {
    let f = data.join("rooms.json");
    let s = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}. Run tools/prepare.py again", f.display()))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", f.display()))
}
