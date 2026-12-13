//! Etat des options et leur effet dans le jeu.
use crate::game::*;
use crate::items::{Action, Setting, Switch, SETTINGS, SWITCHES};
use crate::natives::*;
use crate::vicehook::{Api, Arg::{E, F, I}, Entity};
use std::time::Instant;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, MapVirtualKeyW};

pub struct Trainer {
    pub on: [bool; SWITCHES],
    applied: [bool; SWITCHES],
    pub choice: [usize; SETTINGS],
    pub spots: [Option<[f32; 3]>; 5],
    pub message: Option<(String, Instant)>,
    pub dirty: bool,
    /// Asked from the context menu: show the F2 panel.
    pub open_settings: bool,
    saved_max_wanted: u64,
    tough: Entity,
    tyres: Entity,
    floating: Entity,
    noclip: Entity,
    landing: Option<Landing>,
    last_position: Option<[f32; 3]>,
    pub last_spawn: Option<u64>,
}

impl Default for Trainer {
    fn default() -> Self {
        let mut choice = [0; SETTINGS];
        for s in Setting::ALL {
            choice[s as usize] = s.default_choice();
        }
        Self {
            open_settings: false,
            on: [false; SWITCHES], applied: [false; SWITCHES], choice, spots: [None; 5],
            message: None, dirty: false, saved_max_wanted: 5, tough: [0; 2], tyres: [0; 2],
            floating: [0; 2], noclip: [0; 2], landing: None, last_position: None,
            last_spawn: None,
        }
    }
}

/// Touche physique enfoncee (code materiel : independant d'AZERTY/QWERTY).
unsafe fn held(scan: u32) -> bool {
    let vk = MapVirtualKeyW(scan, 1); // 1 : code materiel vers touche
    GetAsyncKeyState(vk as i32) < 0
}

/// Une option qui suit le vehicule : l'ancien redevient normal quand on change.
unsafe fn follow(api: &Api, old: &mut Entity, new: Entity, id: u64, on: u64) {
    if *old != [0; 2] && *old != new {
        api.call(id, &[E(*old), I(1 - on)]);
    }
    if new != [0; 2] {
        api.call(id, &[E(new), I(on)]);
    }
    *old = new;
}

impl Trainer {
    pub fn is(&self, s: Switch) -> bool {
        self.on[s as usize]
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }

    pub fn toggle(&mut self, s: Switch) {
        self.on[s as usize] ^= true;
        self.dirty = true;
    }

    #[allow(dead_code)]
    pub fn change(&mut self, s: Setting, step: isize) {
        let i = &mut self.choice[s as usize];
        *i = (*i as isize + step).rem_euclid(s.count() as isize) as usize;
        self.dirty = true;
    }

    pub unsafe fn apply(&mut self, api: &Api, s: Setting) {
        let i = self.choice[s as usize];
        let value = s.value(i);
        match s {
            Setting::Stars => {
                self.on[Switch::NeverWanted as usize] = false;
                let ped = ped(api);
                api.call(RAISE_PLAYER_WANTED_LEVEL, &[E(ped), I(value as u64)]);
            }
            Setting::Boost => match vehicle(api) {
                Some(v) => {
                    api.call(SET_VEHICLE_FORWARD_SPEED, &[E(v), F(value), I(0)]);
                }
                None => self.say("Tu n'es pas dans un vehicule"),
            },
            Setting::Hour => {
                api.call(SET_CLOCK_TIME, &[I(value as u64), I(0), I(0), I(0)]);
            }
            Setting::GameSpeed => {
                api.call(SET_TIME_SCALE, &[F(value)]);
            }
            Setting::Gravity => {
                api.call(SET_GRAVITY_LEVEL, &[I(i as u64)]);
            }
            Setting::Jump => {
                let target = body(api);
                let at = position(api, target);
                let way = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(target)]));
                self.last_position = Some(at);
                place(api, target, [at[0] + way[0] * value, at[1] + way[1] * value, at[2] + 0.5]);
            }
            Setting::Wind => {
                api.call(SET_WIND_SPEED, &[F(value)]);
            }
            Setting::Opacity => {
                let ped = ped(api);
                api.call(SET_ENTITY_ALPHA, &[E(ped), I(value as u64), I(0)]);
            }
            // Reglages du menu : rien a envoyer au jeu.
            Setting::Position | Setting::Accent | Setting::NoclipSpeed
            | Setting::CtxKey | Setting::CtxSens | Setting::CtxRange | Setting::Language => {}
        }
    }

    unsafe fn travel(&mut self, api: &Api, x: f32, y: f32) {
        self.last_position = Some(position(api, body(api)));
        self.landing = Some(Landing::start(api, x, y));
        self.say("Teleportation...");
    }

    unsafe fn jump_to(&mut self, api: &Api, at: [f32; 3]) {
        let target = body(api);
        self.last_position = Some(position(api, target));
        place(api, target, at);
    }

    pub unsafe fn run(&mut self, api: &Api, action: &Action) {
        let ped = ped(api);
        let car = vehicle(api);
        let needs_car = matches!(action,
            Action::Repair | Action::Flip | Action::Stop | Action::Wash | Action::Dirty | Action::Engine(_)
            | Action::Lights(_) | Action::Doors(_) | Action::Lock(_));
        if needs_car && car.is_none() {
            return self.say("Tu n'es pas dans un vehicule");
        }
        let v = car.unwrap_or([0; 2]);
        match *action {
            Action::Heal => {
                let max = api.call(GET_ENTITY_MAX_HEALTH, &[E(ped), I(0)])[0] & 0xFFFF_FFFF;
                if max > 0 {
                    api.call(SET_ENTITY_HEALTH, &[E(ped), I(max), E([0; 2]), I(0), I(0)]);
                    self.say("Soigne");
                }
            }
            Action::Clean => {
                api.call(CLEAR_PED_BLOOD_DAMAGE, &[E(ped)]);
                self.say("Sang nettoye");
            }
            Action::ClearWanted => {
                api.call(CLEAR_PLAYER_WANTED_LEVEL, &[E(ped)]);
                self.say("Etoiles effacees");
            }
            Action::Repair => {
                api.call(SET_VEHICLE_FIXED, &[E(v)]);
                self.say("Vehicule repare");
            }
            Action::Stop => {
                api.call(SET_VEHICLE_FORWARD_SPEED, &[E(v), F(0.0), I(0)]);
            }
            Action::Flip => {
                api.call(SET_VEHICLE_ON_GROUND_PROPERLY, &[E(v), I(0), I(0), I(0)]);
            }
            Action::Wash => {
                api.call(SET_VEHICLE_DIRT_LEVEL, &[E(v), F(0.0)]);
            }
            Action::Dirty => {
                api.call(SET_VEHICLE_DIRT_LEVEL, &[E(v), F(15.0)]);
            }
            Action::Engine(on) => {
                api.call(SET_VEHICLE_ENGINE_ON, &[E(v), I(on as u64), I(1), I(0)]);
            }
            Action::Lights(mode) => {
                api.call(SET_VEHICLE_LIGHTS, &[E(v), I(mode)]);
            }
            Action::Doors(None) => {
                api.call(SET_VEHICLE_DOORS_SHUT, &[E(v), I(0)]);
            }
            Action::Doors(Some(door)) => {
                api.call(SET_VEHICLE_DOOR_OPEN, &[E(v), I(door), I(0), I(0)]);
            }
            Action::Lock(state) => {
                api.call(SET_VEHICLE_DOORS_LOCKED, &[E(v), I(state)]);
            }
            Action::Spawn(key) => self.spawn(api, key),
            Action::Weather(hash) => {
                api.call(SET_WEATHER_TYPE, &[I(hash as u64), I(1), I(1), I(0), F(0.0), I(2), I(0)]);
                self.say("Meteo changee");
            }
            Action::WeatherAuto => {
                api.call(CLEAR_WEATHER_TYPE_PERSIST, &[]);
                self.say("Meteo du jeu");
            }
            Action::Travel(x, y) => self.travel(api, x, y),
            Action::Waypoint => match waypoint(api) {
                Some(at) => self.travel(api, at[0], at[1]),
                None => self.say("Place un marqueur sur la carte"),
            },
            Action::Back => match self.last_position {
                Some(at) => self.jump_to(api, at),
                None => self.say("Aucune position precedente"),
            },
            Action::Save(slot) => {
                self.spots[slot] = Some(position(api, ped));
                self.dirty = true;
                self.say(format!("{} {}", crate::lang::tr("Position enregistree :"), slot + 1));
            }
            Action::Load(slot) => match self.spots[slot] {
                Some(at) => self.jump_to(api, at),
                None => self.say("Emplacement vide"),
            },
            Action::ConfigSave(slot) => {
                let saved = crate::settings::save_slot(self, slot);
                self.say(if saved { "Config enregistree" } else { "Ecriture impossible" });
            }
            Action::ConfigLoad(slot) => {
                if crate::settings::load_slot(self, slot) {
                    self.reapply(api);
                    self.say("Config chargee");
                } else {
                    self.say("Config vide");
                }
            }
            Action::ConfigDelete(slot) => {
                let deleted = crate::settings::delete_slot(slot);
                self.say(if deleted { "Config supprimee" } else { "Config vide" });
            }
            Action::ConfigReset => {
                crate::settings::reset(self);
                self.reapply(api);
                self.say("Reglages reinitialises");
            }
            Action::Eject => {}
        }
    }

    /// Renvoie au jeu les reglages qui ne sont pas reappliques a chaque image.
    unsafe fn reapply(&mut self, api: &Api) {
        for s in [Setting::GameSpeed, Setting::Gravity, Setting::Wind, Setting::Opacity] {
            self.apply(api, s);
        }
        self.dirty = true;
    }

    unsafe fn spawn(&mut self, api: &Api, key: u64) {
        let ped = ped(api);
        let at = position(api, ped);
        let way = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(ped)]));
        let front = [at[0] + way[0] * 5.0, at[1] + way[1] * 5.0, at[2] + 0.5];
        let enter = self.is(Switch::EnterSpawned);
        self.spawn_at(api, key, front, enter);
    }

    pub unsafe fn spawn_at(&mut self, api: &Api, key: u64, at: [f32; 3], enter: bool) {
        let ped = ped(api);
        let heading = f32::from_bits(api.call(GET_ENTITY_HEADING, &[E(ped)])[0] as u32);
        match api.spawn_vehicle(key, at, heading) {
            Some(car) => {
                api.call(SET_ENTITY_VISIBLE, &[E(car), I(1)]);
                self.last_spawn = Some(key);
                if enter {
                    api.call(SET_PED_INTO_VEHICLE, &[E(ped), E(car), I(-1i64 as u64)]);
                }
                self.say("Vehicule cree");
            }
            None => {
                crate::log::write(&format!("creation refusee : {key:#018X}"));
                self.say("Le jeu a refuse ce vehicule");
            }
        }
    }

    /// Voler : ZQSD selon la camera, Espace monte, Ctrl descend, Maj accelere.
    unsafe fn fly(&mut self, api: &Api) {
        let active = self.is(Switch::Noclip);
        let target = if active { body(api) } else { [0; 2] };
        if self.noclip != target && self.noclip != [0; 2] {
            api.call(SET_ENTITY_COLLISION, &[E(self.noclip), I(1), I(1), I(0)]);
            api.call(FREEZE_ENTITY_POSITION, &[E(self.noclip), I(0)]);
        }
        self.noclip = target;
        if !active {
            return;
        }
        api.call(FREEZE_ENTITY_POSITION, &[E(target), I(1)]);
        api.call(SET_ENTITY_COLLISION, &[E(target), I(0), I(0), I(0)]);
        let yaw = camera(api).2;
        let speed = Setting::NoclipSpeed.value(self.choice[Setting::NoclipSpeed as usize])
            * if held(0x2A) { 4.0 } else { 1.0 };
        let axis = |plus, minus| (held(plus) as i32 - held(minus) as i32) as f32 * speed;
        let (ahead, side, up) = (axis(0x11, 0x1F), axis(0x20, 0x1E), axis(0x39, 0x2E));
        let at = position(api, target);
        place(api, target, [
            at[0] - yaw.sin() * ahead + yaw.cos() * side,
            at[1] + yaw.cos() * ahead + yaw.sin() * side,
            at[2] + up,
        ]);
        api.call(SET_ENTITY_HEADING, &[E(target), F(yaw)]);
    }

    /// Appele a chaque image.
    pub unsafe fn tick(&mut self, api: &Api) {
        let ped = ped(api);
        let (on, was) = (self.on, self.applied);
        let is = |s: Switch| on[s as usize];
        // Some(valeur) tant que c'est actif, puis une derniere fois pour l'enlever.
        let state = |s: Switch| (on[s as usize] || was[s as usize]).then_some(on[s as usize]);

        // (option, fonction, valeur quand actif, valeur quand inactif)
        for (switch, id, active, inactive) in [
            (Switch::God, SET_ENTITY_INVINCIBLE, 1, 0),
            (Switch::NoRagdoll, SET_PED_CAN_RAGDOLL, 0, 1),
            (Switch::Invisible, SET_ENTITY_VISIBLE, 0, 1),
            (Switch::Frozen, FREEZE_ENTITY_POSITION, 1, 0),
            (Switch::PoliceBlind, SET_POLICE_IGNORE_PLAYER, 1, 0),
            (Switch::Ignored, SET_EVERYONE_IGNORE_PLAYER, 1, 0),
            (Switch::InfiniteAmmo, SET_PED_INFINITE_AMMO_CLIP, 1, 0),
            (Switch::StuckOnBike, SET_PED_KNOCKED_OFF_VEHICLE, 1, 0),
        ] {
            if let Some(v) = state(switch) {
                api.call(id, &[E(ped), I(if v { active } else { inactive })]);
            }
        }
        if let Some(v) = state(Switch::FastRun) {
            api.call(SET_PED_MOVE_RATE_OVERRIDE, &[E(ped), F(if v { 1.15 } else { 1.0 })]);
        }
        if let Some(v) = state(Switch::NoCops) {
            api.call(SET_CREATE_RANDOM_COPS, &[I(!v as u64)]);
        }
        if let Some(v) = state(Switch::FrozenClock) {
            api.call(PAUSE_CLOCK, &[I(v as u64), I(0)]);
        }
        if let Some(v) = state(Switch::NeverWanted) {
            if v {
                if !was[Switch::NeverWanted as usize] {
                    self.saved_max_wanted = api.call(GET_MAX_WANTED_LEVEL, &[])[0] & 0xFFFF_FFFF;
                }
                api.call(SET_MAX_WANTED_LEVEL, &[I(0)]);
                api.call(CLEAR_PLAYER_WANTED_LEVEL, &[E(ped)]);
            } else {
                let max = if self.saved_max_wanted == 0 { 5 } else { self.saved_max_wanted };
                api.call(SET_MAX_WANTED_LEVEL, &[I(max)]);
            }
        }
        if is(Switch::NoTraffic) {
            for id in [VEHICLE_DENSITY, RANDOM_VEHICLE_DENSITY, PARKED_VEHICLE_DENSITY] {
                api.call(id, &[F(0.0)]);
            }
        }
        if is(Switch::NoPeds) {
            api.call(PED_DENSITY, &[F(0.0)]);
        }
        if is(Switch::Panic) {
            api.call(PEDS_FLEE, &[E(ped)]);
        }
        let car = vehicle(api).unwrap_or([0; 2]);
        let pick = |s: Switch| if is(s) { car } else { [0; 2] };
        follow(api, &mut self.tough, pick(Switch::ToughVehicle), SET_ENTITY_INVINCIBLE, 1);
        follow(api, &mut self.tyres, pick(Switch::ToughTyres), SET_VEHICLE_TYRES_CAN_BURST, 0);
        follow(api, &mut self.floating, pick(Switch::NoCarGravity), SET_VEHICLE_GRAVITY, 0);
        if is(Switch::AutoRepair) && car != [0; 2] {
            api.call(SET_VEHICLE_FIXED, &[E(car)]);
        }
        let speed = Setting::GameSpeed.value(self.choice[Setting::GameSpeed as usize]);
        if speed != 1.0 {
            api.call(SET_TIME_SCALE, &[F(speed)]);
        }
        self.fly(api);
        if let Some(landing) = self.landing.as_mut() {
            if let Some(found) = landing.step(api) {
                self.landing = None;
                self.say(if found { "Arrive" } else { "Sol introuvable" });
            }
        }
        self.applied = on;
    }

    /// Avant l'ejection : tout revient a la normale.
    pub unsafe fn restore(&mut self, api: &Api) {
        self.on = [false; SWITCHES];
        if self.landing.take().is_some() {
            let target = body(api);
            api.call(FREEZE_ENTITY_POSITION, &[E(target), I(0)]);
        }
        for s in [Setting::GameSpeed, Setting::Gravity, Setting::Wind, Setting::Opacity] {
            self.choice[s as usize] = s.default_choice();
            self.apply(api, s);
        }
        api.call(CLEAR_WEATHER_TYPE_PERSIST, &[]);
        self.tick(api);
    }
}
