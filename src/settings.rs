//! Reglages : enregistres tout seuls (settings.txt) et dans 5 configurations au choix.
//! Tout est dans %APPDATA%\mod_menu_vi.
use crate::items::{Setting, Switch};
use crate::trainer::Trainer;
use std::path::PathBuf;

// Jamais memorisees : surprenantes au demarrage.
const FORGOTTEN: [Switch; 2] = [Switch::Frozen, Switch::Noclip];

fn path() -> PathBuf {
    crate::log::folder().join("settings.txt")
}

fn slot_path(slot: usize) -> PathBuf {
    crate::log::folder().join(format!("config_{}.txt", slot + 1))
}

/// Valeurs d'origine. La langue et les positions enregistrees sont conservees.
pub fn reset(t: &mut Trainer) {
    t.on = Default::default();
    for s in [Switch::Hotkeys, Switch::EnterSpawned, Switch::ContextMenu, Switch::CtxInfo, Switch::CtxPeds,
        Switch::CtxVehicles, Switch::CtxObjects, Switch::CtxWorld, Switch::CtxSelf] {
        t.on[s as usize] = true;
    }
    for s in Setting::ALL {
        if !matches!(s, Setting::Language) {
            t.choice[s as usize] = s.default_choice();
        }
    }
}

fn read(t: &mut Trainer, text: &str) {
    for line in text.lines() {
        let mut f = line.split_whitespace();
        let key = f.next();
        let n: Vec<f32> = f.filter_map(|v| v.parse().ok()).collect();
        match (key, n.as_slice()) {
            (Some("switch"), &[i, v]) => {
                if let Some(s) = t.on.get_mut(i as usize) {
                    *s = v != 0.0;
                }
            }
            (Some("choice"), &[i, v]) => {
                if let Some(&s) = Setting::ALL.get(i as usize) {
                    t.choice[s as usize] = (v as usize).min(s.count() - 1);
                }
            }
            (Some("spot"), &[i, x, y, z]) => {
                if let Some(s) = t.spots.get_mut(i as usize) {
                    *s = Some([x, y, z]);
                }
            }
            _ => {}
        }
    }
    for s in FORGOTTEN {
        t.on[s as usize] = false;
    }
    // La vitesse du jeu repart toujours a la normale.
    t.choice[Setting::GameSpeed as usize] = Setting::GameSpeed.default_choice();
}

fn write(t: &Trainer, to: PathBuf) -> bool {
    let mut text = String::new();
    for (i, v) in t.on.iter().enumerate() {
        text += &format!("switch {i} {}\n", *v as u8);
    }
    for (i, v) in t.choice.iter().enumerate() {
        text += &format!("choice {i} {v}\n");
    }
    for (i, p) in t.spots.iter().enumerate() {
        if let Some([x, y, z]) = p {
            text += &format!("spot {i} {x} {y} {z}\n");
        }
    }
    let result = std::fs::write(to, text);
    if let Err(e) = &result {
        crate::log::write(&format!("reglages non enregistres : {e}"));
    }
    result.is_ok()
}

pub fn load(t: &mut Trainer) {
    reset(t);
    if let Ok(text) = std::fs::read_to_string(path()) {
        read(t, &text);
    }
}

pub fn save(t: &Trainer) {
    write(t, path());
}

pub fn save_slot(t: &Trainer, slot: usize) -> bool {
    write(t, slot_path(slot))
}

pub fn load_slot(t: &mut Trainer, slot: usize) -> bool {
    std::fs::read_to_string(slot_path(slot)).map(|text| read(t, &text)).is_ok()
}

pub fn delete_slot(slot: usize) -> bool {
    std::fs::remove_file(slot_path(slot)).is_ok()
}
