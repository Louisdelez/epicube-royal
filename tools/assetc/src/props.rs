// Armes : dans les modèles d'origine le canon pointe vers -X. `grip` est le point
// (en unités du modèle, relevé sur les aperçus) qui vient dans la main.
/// Pioche : manche le long de +Z, pointe du côté qui frappe.
const PICK: [[f32; 3]; 3] = [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]];

const PROPS: &[Prop] = &[
    Prop { src: "Ironwood_War_Pick", out: "pickaxe", tris: 5000, tex: 512, axes: PICK, length: 0.90, grip: [0.0, -0.48, 0.0] },
    Prop { src: "Desert_Carbine", out: "rifle", tris: 6000, tex: 512, axes: BACK, length: 0.90, grip: [0.40, -0.12, 0.0] },
    Prop { src: "Vintage_Pump_Action_Shotgun", out: "shotgun", tris: 6000, tex: 512, axes: BACK, length: 1.0, grip: [0.43, -0.02, 0.0] },
    Prop { src: "Urban_Raptor", out: "smg", tris: 6000, tex: 512, axes: BACK, length: 0.66, grip: [0.39, -0.11, 0.0] },
    Prop { src: "Rustbound_Minigun", out: "minigun", tris: 8000, tex: 512, axes: BACK, length: 1.10, grip: [0.82, 0.19, 0.0] },
    Prop { src: "Thunderstrike_Launcher", out: "rocket", tris: 6000, tex: 512, axes: BACK, length: 1.15, grip: [0.32, -0.14, 0.0] },
    Prop { src: "Ironwood_Sidearm", out: "pistol", tris: 5000, tex: 512, axes: BACK, length: 0.36, grip: [0.55, -0.12, 0.0] },
    Prop { src: "Weathered_Marksman_Rifle", out: "sniper", tris: 6000, tex: 512, axes: BACK, length: 1.35, grip: [0.51, -0.10, 0.0] },
    // Objets de soin : tenus devant la main.
    Prop { src: "Field_Medic_Bundle", out: "bandage", tris: 4000, tex: 512, axes: ID, length: 0.26, grip: [0.0, 0.0, -0.65] },
    Prop { src: "Emergency_Medkit", out: "medkit", tris: 4000, tex: 512, axes: ID, length: 0.38, grip: [0.0, 0.0, -0.70] },
    Prop { src: "Azure_Elixir", out: "mini", tris: 3000, tex: 512, axes: ID, length: 0.24, grip: [0.0, 0.0, -0.55] },
    Prop { src: "Blue_Elixir_Jar", out: "big", tris: 4000, tex: 512, axes: ID, length: 0.34, grip: [0.0, 0.0, -0.80] },
    // Coffres, caisses de munitions, munitions et matériaux : posés sur leur base, de face.
    Prop { src: "fa5599c9", out: "x_chest", tris: 2500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "b24c20da", out: "x_chesto", tris: 2500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "c54e7114", out: "x_abox", tris: 2500, tex: 512, axes: ID, length: 0.65, grip: [0.0; 3] },
    Prop { src: "f75ff00b", out: "x_aboxo", tris: 2500, tex: 512, axes: ID, length: 0.65, grip: [0.0; 3] },
    Prop { src: "06f69cf9", out: "x_arifle", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "1e54e984", out: "x_ashell", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "a6b4a3eb", out: "x_aheavy", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "bc43616f", out: "x_alight", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "be3c0efe", out: "x_arocket", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "df89aa46", out: "x_mwood", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "17e1d78a", out: "x_mbrick", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
    Prop { src: "e344e7a1", out: "x_mmetal", tris: 1500, tex: 512, axes: ID, length: 1.0, grip: [0.0; 3] },
];
