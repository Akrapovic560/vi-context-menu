//! Les pages du menu. Ajoute tes options ici.
#![allow(dead_code)]



#[derive(Clone, Copy)]
pub enum Switch {
    God, NoRagdoll, Invisible, FastRun, Frozen, Noclip,
    NeverWanted, PoliceBlind, Ignored, NoCops, InfiniteAmmo,
    ToughVehicle, ToughTyres, AutoRepair, StuckOnBike, NoCarGravity, EnterSpawned,
    NoTraffic, NoPeds, Panic, FrozenClock, Hotkeys,
    ContextMenu, CtxSlowMo, CtxInfo, CtxPeds, CtxVehicles, CtxObjects, CtxWorld, CtxSelf,
}
pub const SWITCHES: usize = Switch::CtxSelf as usize + 1;

/// Reglage a plusieurs valeurs : gauche/droite pour choisir, Entree pour appliquer.
#[derive(Clone, Copy)]
pub enum Setting {
    Stars, Boost, Hour, GameSpeed, Gravity, Jump, Wind, Opacity, NoclipSpeed, Position, Accent,
    CtxKey, CtxSens, CtxRange, Language,
}
pub const SETTINGS: usize = 15;

pub const ACCENTS: [(&str, u32); 5] = [
    ("Turquoise", 0x4FD1C5FF),
    ("Vert", 0x22E05AFF),
    ("Rose", 0xFF6FB5FF),
    ("Orange", 0xFF9F43FF),
    ("Bleu", 0x5B9DFFFF),
];
const GRAVITIES: [&str; 4] = ["Normale", "Faible", "Tres faible", "Aucune"];

impl Setting {
    pub const ALL: [Setting; SETTINGS] = [
        Self::Stars, Self::Boost, Self::Hour, Self::GameSpeed, Self::Gravity, Self::Jump,
        Self::Wind, Self::Opacity, Self::NoclipSpeed, Self::Position, Self::Accent,
        Self::CtxKey, Self::CtxSens, Self::CtxRange, Self::Language,
    ];

    fn values(self) -> &'static [f32] {
        match self {
            Self::Stars => &[1.0, 2.0, 3.0, 4.0, 5.0],
            Self::Boost => &[30.0, 60.0, 90.0, 130.0, 200.0],
            Self::Hour => &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0,
                15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 21.0, 22.0, 23.0],
            Self::GameSpeed => &[0.1, 0.25, 0.5, 0.75, 1.0],
            Self::Gravity => &[0.0, 1.0, 2.0, 3.0],
            Self::Jump => &[5.0, 15.0, 50.0, 200.0],
            Self::Wind => &[0.0, 3.0, 6.0, 12.0],
            Self::Opacity => &[50.0, 100.0, 180.0, 255.0],
            Self::NoclipSpeed => &[0.25, 0.75, 2.0, 5.0],
            Self::Position => &[0.0, 1.0],
            Self::Accent => &[0.0, 1.0, 2.0, 3.0, 4.0],
            Self::CtxKey => &[0.0, 1.0, 2.0],
            Self::CtxSens => &[0.5, 0.75, 1.0, 1.5, 2.0],
            Self::CtxRange => &[25.0, 50.0, 100.0, 300.0],
            Self::Language => &[0.0, 1.0],
        }
    }

    pub fn count(self) -> usize {
        self.values().len()
    }

    pub fn value(self, i: usize) -> f32 {
        self.values()[i.min(self.count() - 1)]
    }

    pub fn default_choice(self) -> usize {
        match self {
            Self::Boost | Self::Jump | Self::NoclipSpeed => 1,
            Self::CtxSens | Self::CtxRange => 2,
            Self::Hour => 12,
            Self::GameSpeed => 4,
            Self::Opacity => 3,
            _ => 0,
        }
    }

    pub fn label(self, i: usize) -> String {
        let v = self.value(i);
        match self {
            Self::Hour => format!("{v:02.0}:00"),
            Self::GameSpeed => format!("{v}x"),
            Self::Gravity => GRAVITIES[i.min(3)].into(),
            Self::Jump | Self::CtxRange => format!("{v} m"),
            Self::CtxKey => ["Ctrl", "Alt", "Clic molette"][i.min(2)].into(),
            Self::CtxSens => format!("{v}x"),
            Self::Language => ["English", "Francais"][i.min(1)].into(),
            Self::Position => ["Gauche", "Droite"][i.min(1)].into(),
            Self::Accent => ACCENTS[i.min(4)].0.into(),
            _ => format!("{v}"),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    Heal, Clean, ClearWanted,
    Repair, Flip, Stop, Wash, Dirty, Engine(bool), Lights(u64), Doors(Option<u64>), Lock(u64),
    Spawn(u64),
    Weather(u32), WeatherAuto,
    Travel(f32, f32), Waypoint, Back, Save(usize), Load(usize),
    ConfigSave(usize), ConfigLoad(usize), ConfigDelete(usize), ConfigReset,
    Eject,
}

