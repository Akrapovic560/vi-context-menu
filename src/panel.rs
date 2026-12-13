//! Settings panel (F2), laid out like VI Mod Menu: arrows move, left/right change, Enter selects.

use crate::items::{Action, Setting, Switch, ACCENTS};
use crate::trainer::Trainer;
use crate::vicehook::{Align, Api};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

struct Item {
    name: String,
    kind: Kind,
}

enum Kind {
    Page(Vec<Item>),
    Toggle(Switch),
    Choice(Setting),
    Action(Action),
}

fn item(name: impl Into<String>, kind: Kind) -> Item {
    Item { name: name.into(), kind }
}

fn tree() -> Vec<Item> {
    let toggle = |name: &str, s| item(name, Kind::Toggle(s));
    let choice = |name: &str, s| item(name, Kind::Choice(s));
    let slots = |f: fn(usize) -> Action| {
        (0..5).map(|i| item(format!("Config {}", i + 1), Kind::Action(f(i)))).collect::<Vec<_>>()
    };
    vec![
        choice("Langue", Setting::Language),
        choice("Couleur", Setting::Accent),
        choice("Position", Setting::Position),
        choice("Touche du menu", Setting::CtxKey),
        choice("Vitesse du curseur", Setting::CtxSens),
        choice("Portee", Setting::CtxRange),
        toggle("Ralentir le temps", Switch::CtxSlowMo),
        toggle("Infos au survol", Switch::CtxInfo),
        item("Selection", Kind::Page(vec![
            toggle("Moi", Switch::CtxSelf),
            toggle("Personnages", Switch::CtxPeds),
            toggle("Vehicules", Switch::CtxVehicles),
            toggle("Objets", Switch::CtxObjects),
            toggle("Sol et decor", Switch::CtxWorld),
        ])),
        item("Configurations", Kind::Page(vec![
            item("Enregistrer la config", Kind::Page(slots(Action::ConfigSave))),
            item("Charger une config", Kind::Page(slots(Action::ConfigLoad))),
            item("Supprimer une config", Kind::Page(slots(Action::ConfigDelete))),
            item("Reinitialiser les reglages", Kind::Action(Action::ConfigReset)),
        ])),
        item("Ejecter le menu", Kind::Action(Action::Eject)),
    ]
}

const Y: f32 = 0.06;
const W: f32 = 0.25;
const HEADER: f32 = 0.062;
const ROW: f32 = 0.038;
const FOOTER: f32 = 0.034;
const VISIBLE: usize = 14;

const PANEL: u32 = 0x0F1117F2;
const HEAD: u32 = 0x161922FF;
const SELECT: u32 = 0xFFFFFF14;
const TEXT: u32 = 0xE8EAEDFF;
const MUTED: u32 = 0x7C8391FF;
const OFF: u32 = 0x3A3F4BFF;

pub struct Menu {
    pub open: bool,
    root: Vec<Item>,
    /// Ligne choisie a chaque niveau ; la derniere est la page affichee.
    path: Vec<usize>,
}

impl Menu {
    pub fn new() -> Self {
        Self { open: false, root: tree(), path: vec![0] }
    }

    fn page(&self) -> (&str, &[Item]) {
        let (mut title, mut items) = ("Accueil", self.root.as_slice());
        for &i in &self.path[..self.path.len() - 1] {
            if let Kind::Page(sub) = &items[i].kind {
                (title, items) = (&items[i].name, sub);
            }
        }
        (title, items)
    }

    /// Renvoie `true` si l'ejection est demandee.
    pub unsafe fn key(&mut self, key: u16, api: &Api, t: &mut Trainer) -> bool {
        if key == VK_F2 {
            self.open = !self.open;
            return false;
        }
        if !self.open || key == 0 {
            return false;
        }
        let count = self.page().1.len();
        let selected = self.path[self.path.len() - 1];
        let up = selected.saturating_sub(VISIBLE);
        let down = (selected + VISIBLE).min(count - 1);
        let mut next = selected;
        match key {
            VK_UP => next = (selected + count - 1) % count,
            VK_DOWN => next = (selected + 1) % count,
            VK_PRIOR => next = up,
            VK_NEXT => next = down,
            VK_BACK => {
                if self.path.len() == 1 {
                    self.open = false;
                } else {
                    self.path.pop();
                }
                return false;
            }
            // Gauche/droite : change une valeur, sinon saute d'un ecran.
            VK_LEFT | VK_RIGHT => match self.page().1[selected].kind {
                Kind::Choice(s) => t.change(s, if key == VK_LEFT { -1 } else { 1 }),
                _ => next = if key == VK_LEFT { up } else { down },
            },
            VK_RETURN => {
                let item = &self.page().1[selected];
                match item.kind {
                    Kind::Page(_) => {
                        self.path.push(0);
                        return false;
                    }
                    Kind::Toggle(s) => t.toggle(s),
                    Kind::Choice(s) => t.apply(api, s),
                    Kind::Action(Action::Eject) => return true,
                    Kind::Action(a) => t.run(api, &a),
                }
            }
            _ => {}
        }
        if let Some(last) = self.path.last_mut() {
            *last = next;
        }
        false
    }

    pub unsafe fn draw(&self, api: &Api, t: &Trainer) {
        let accent = ACCENTS[t.choice[Setting::Accent as usize]].1;
        let x = if t.choice[Setting::Position as usize] == 0 { 0.025 } else { 0.975 - W };
        if !self.open {
            return;
        }
        let (title, items) = self.page();
        let selected = self.path[self.path.len() - 1];
        let shown = items.len().min(VISIBLE);
        let first = selected.saturating_sub(VISIBLE / 2).min(items.len() - shown);
        let body = shown as f32 * ROW + 0.012;
        api.rect(x, Y, W, HEADER + body + FOOTER, PANEL);
        api.rect(x, Y, W, HEADER, HEAD);
        api.rect(x, Y, W, 0.003, accent);
        api.text("CONTEXT MENU", x + 0.012, Y + 0.012, 0.024, TEXT, Align::Left);
        api.text(title, x + 0.012, Y + 0.039, 0.016, accent, Align::Left);
        let position = format!("{} / {}", selected + 1, items.len());
        api.text(&position, x + W - 0.012, Y + 0.039, 0.016, MUTED, Align::Right);

        let right = x + W - 0.012;
        for (line, item) in items.iter().enumerate().skip(first).take(shown) {
            let y = Y + HEADER + 0.006 + (line - first) as f32 * ROW;
            let active = line == selected;
            if active {
                api.bar(0, x, y, W, ROW, SELECT);
                api.bar(1, x, y, 0.0025, ROW, accent);
            }
            let color = if active { TEXT } else { 0xBDC1C9FF };
            let name: String = crate::lang::tr(&item.name).chars().take(30).collect();
            api.text(&name, x + 0.012, y + 0.008, 0.02, color, Align::Left);
            match item.kind {
                Kind::Page(_) => api.arrow(right - 0.004, y + ROW / 2.0, 0.014, if active { accent } else { MUTED }),
                Kind::Toggle(s) => {
                    let on = t.is(s);
                    let (w, h) = (0.022, 0.018);
                    let (sx, sy) = (right - w, y + (ROW - h) / 2.0);
                    api.rect(sx, sy, w, h, if on { accent } else { OFF });
                    let knob = if on { sx + w - 0.0095 } else { sx + 0.0015 };
                    api.rect(knob, sy + 0.0025, 0.008, h - 0.005, if on { PANEL | 0xFF } else { MUTED });
                }
                Kind::Choice(s) => {
                    let value = s.label(t.choice[s as usize]);
                    if active {
                        api.choice(&value, right, y + 0.008, 0.019, accent);
                    } else {
                        api.text(&value, right, y + 0.008, 0.019, MUTED, Align::Right);
                    }
                }
                Kind::Action(_) => {}
            }
        }
        // Barre de defilement.
        if items.len() > shown {
            let track = shown as f32 * ROW;
            let size = (track * shown as f32 / items.len() as f32).max(0.012);
            let top = (track - size) * first as f32 / (items.len() - shown) as f32;
            api.rect(x + W - 0.004, Y + HEADER + 0.006 + top, 0.002, size, accent);
        }

        let foot = Y + HEADER + body;
        api.rect(x + 0.012, foot, W - 0.024, 0.0012, OFF);
        match &t.message {
            Some((text, at)) if at.elapsed().as_secs_f32() < 3.0 => {
                api.text(text, x + W / 2.0, foot + 0.009, 0.017, accent, Align::Center);
            }
            _ => api.text("Entree valider   Retour   Gauche/Droite   F2",
                x + W / 2.0, foot + 0.01, 0.014, MUTED, Align::Center),
        }
    }
}


/// Picture of the README: SHOWCASE=docs cargo test --release --lib showcase -- --test-threads=1
#[cfg(test)]
mod showcase {
    use super::*;
    use crate::overlay::film::{take, Film};

    #[test]
    fn showcase_settings() {
        let Some(folder) = std::env::var_os("SHOWCASE").map(std::path::PathBuf::from) else { return };
        let api = crate::vicehook::offline();
        let mut trainer = Trainer::default();
        crate::settings::reset(&mut trainer);
        let mut menu = Menu::new();
        let mut film = Film::new((24, 36, 528, 640));
        unsafe {
            menu.key(VK_F2, &api, &mut trainer);
            menu.key(VK_DOWN, &api, &mut trainer);
            menu.key(VK_DOWN, &api, &mut trainer);
            menu.key(VK_DOWN, &api, &mut trainer);
            menu.draw(&api, &trainer);
        }
        film.shoot(&take(), None);
        film.png(&folder.join("settings.png"));
    }
}
