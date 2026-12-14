//! The Weapons menu: every weapon of the game, loadouts, and what your shots do.

use crate::context::Out;
use crate::game::*;
use crate::natives::*;
use crate::rob::Give;
use crate::trainer::Trainer;
use crate::vicehook::{Api, Arg::*, Entity};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

const DATA: &str = include_str!("../data/weapons.txt");

/// Game group of a weapon, and its title in the menu.
const GROUPS: [(&str, &str); 11] = [
    ("GROUP_PISTOL", "Pistolets"), ("GROUP_REVOLVER", "Revolvers"), ("GROUP_SMG", "Pistolets-mitrailleurs"),
    ("GROUP_RIFLE", "Fusils d'assaut"), ("GROUP_REPEATER", "Carabines"), ("GROUP_MG", "Mitrailleuses"),
    ("GROUP_SHOTGUN", "Fusils a pompe"), ("GROUP_SNIPER", "Snipers"), ("GROUP_HEAVY", "Armes lourdes"),
    ("GROUP_THROWN", "Projectiles"), ("GROUP_MELEE", "Melee"),
];
const OTHER: &str = "Outils et divers";

pub struct Weapon {
    pub hash: u32,
    pub name: &'static str,
    pub group: &'static str,
}

static LIST: OnceLock<Vec<Weapon>> = OnceLock::new();

/// (hash, name) of every line of the table.
fn table() -> impl Iterator<Item = (u32, &'static str)> {
    DATA.lines().filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(' ').and_then(|(h, name)| Some((u32::from_str_radix(h, 16).ok()?, name.trim()))))
}

/// Sorted by category then name; a name used twice is numbered so both can be chosen.
fn sorted(mut found: Vec<(u32, &'static str, usize)>) -> Vec<Weapon> {
    found.sort_by_key(|w| (w.2, w.1));
    let mut list: Vec<Weapon> = Vec::new();
    for (i, &(hash, name, group)) in found.iter().enumerate() {
        let twins = found[..i].iter().filter(|w| w.1 == name).count();
        let name = if twins > 0 { &*Box::leak(format!("{name} #{}", twins + 1).into_boxed_str()) } else { name };
        list.push(Weapon { hash, name, group: GROUPS.get(group).map_or(OTHER, |g| g.1) });
    }
    list
}

/// Asks the game, once, which lines of the table are weapons.
pub unsafe fn load(api: &Api) {
    LIST.get_or_init(|| {
        let groups = GROUPS.map(|g| crate::data::joaat(g.0));
        let mut seen = Vec::new();
        let mut found = Vec::new();
        for (hash, name) in table() {
            if seen.contains(&hash) || name == "Unarmed" {
                continue;
            }
            seen.push(hash);
            if api.call(IS_WEAPON_VALID, &[I(hash as u64)])[0] & 0xFF == 0 {
                continue;
            }
            let group = api.call(GET_WEAPONTYPE_GROUP, &[I(hash as u64)])[0] as u32;
            found.push((hash, name, groups.iter().position(|&g| g == group).unwrap_or(GROUPS.len())));
        }
        crate::log::write(&format!("weapons: {} of {} table entries", found.len(), seen.len()));
        sorted(found)
    });
}

pub fn list() -> &'static [Weapon] {
    LIST.get().map_or(&[], Vec::as_slice)
}

/// What shots do. Never saved: nothing explodes by surprise at the next start.
#[derive(Clone, Copy, PartialEq)]
pub enum Effect {
    Explosive,
    BigExplosive,
    Kill,
    Cars,
    Aimbot,
    Rapid,
    Damage2,
    Damage5,
    Damage10,
}

const EFFECTS: usize = 9;
/// Damage multipliers, one at a time.
const DAMAGE: [(Effect, i64); 3] = [(Effect::Damage2, 2), (Effect::Damage5, 5), (Effect::Damage10, 10)];

/// A character whose next wounds are multiplied.
struct Watch {
    ped: Entity,
    health: i64,
    until: Instant,
}

struct Giving {
    weapon: u32,
    give: Option<Give>,
    swapped: bool,
    frames: u32,
}

struct State {
    effects: [bool; EFFECTS],
    watch: Option<Watch>,
    last_fired: Option<Instant>,
    last_extra: Option<Instant>,
    queue: VecDeque<u32>,
    giving: Option<Giving>,
    /// Cars fired, to be removed.
    cars: VecDeque<(Entity, Instant)>,
    /// Model of the last vehicle driven: the one fired.
    model: u64,
    last_shot: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State { effects: [false; EFFECTS], watch: None, last_fired: None, last_extra: None,
    queue: VecDeque::new(), giving: None,
    cars: VecDeque::new(), model: 0, last_shot: None });

pub fn on(effect: Effect) -> bool {
    STATE.lock().unwrap().effects[effect as usize]
}

pub fn toggle(effect: Effect) {
    let mut state = STATE.lock().unwrap();
    let now = !state.effects[effect as usize];
    state.effects[effect as usize] = now;
    if now && DAMAGE.iter().any(|d| d.0 == effect) {
        for (other, _) in DAMAGE {
            state.effects[other as usize] = other == effect;
        }
    }
    // One explosion size at a time.
    if now && effect == Effect::Explosive {
        state.effects[Effect::BigExplosive as usize] = false;
    }
    if now && effect == Effect::BigExplosive {
        state.effects[Effect::Explosive as usize] = false;
    }
}

pub fn give(weapon: u32) {
    STATE.lock().unwrap().queue.push_back(weapon);
}

unsafe fn carries(api: &Api, weapon: u32) -> bool {
    let me = ped(api);
    api.call(IS_PED_CARRYING_WEAPON, &[E(me), I(weapon as u64)])[0] & 0xFF != 0
}

fn loadout_file(slot: usize) -> std::path::PathBuf {
    crate::log::folder().join(format!("loadout_{}.txt", slot + 1))
}

pub unsafe fn save_loadout(api: &Api, t: &mut Trainer, slot: usize) {
    let carried: String = list().iter().filter(|w| carries(api, w.hash))
        .map(|w| format!("{:08X} {}\n", w.hash, w.name)).collect();
    if carried.is_empty() {
        return t.say("Tu ne portes aucune arme");
    }
    let saved = std::fs::write(loadout_file(slot), carried).is_ok();
    t.say(if saved { "Equipement enregistre" } else { "Ecriture impossible" });
}

pub fn load_loadout(t: &mut Trainer, slot: usize) {
    let text = std::fs::read_to_string(loadout_file(slot)).unwrap_or_default();
    let weapons: Vec<u32> = text.lines()
        .filter_map(|l| u32::from_str_radix(l.split(' ').next()?, 16).ok()).collect();
    if weapons.is_empty() {
        return t.say("Emplacement vide");
    }
    STATE.lock().unwrap().queue.extend(weapons);
    t.say("Equipement en cours...");
}

/// The weapon is on the player: ammunition, then in their hands.
unsafe fn ready(api: &Api, weapon: u32) {
    let me = ped(api);
    let ammo = api.call(GET_PED_AMMO_TYPE_FROM_WEAPON, &[E(me), I(weapon as u64)])[0] & 0xFFFF_FFFF;
    if ammo != 0 {
        api.call(SET_PED_AMMO_BY_TYPE, &[E(me), I(ammo), I(500), I(0)]);
    }
    api.call(SET_CURRENT_PED_WEAPON, &[E(me), I(weapon as u64), I(1), I(0), I(0), I(0), I(0)]);
}

/// One weapon at a time: the game needs a moment for each.
unsafe fn deliver(api: &Api, t: &mut Trainer, state: &mut State) {
    let Some(mut now) = state.giving.take() else {
        let Some(weapon) = state.queue.pop_front() else { return };
        if carries(api, weapon) {
            ready(api, weapon);
            return t.say("Arme en main");
        }
        match crate::rob::give(api, weapon, false) {
            Some(give) => state.giving = Some(Giving { weapon, give: Some(give), swapped: false, frames: 0 }),
            None => {
                state.queue.clear();
                t.say("Version du jeu non prise en charge");
            }
        }
        return;
    };
    now.frames += 1;
    let has = carries(api, now.weapon);
    let finished = now.give.as_mut().is_none_or(|g| crate::rob::done(g));
    if has && finished {
        ready(api, now.weapon);
        return t.say("Arme en main");
    }
    if finished && !now.swapped && now.frames > 20 {
        // No room: it replaces the weapon of the same kind.
        now.swapped = true;
        now.give = crate::rob::give(api, now.weapon, true);
    }
    if now.frames > 120 {
        crate::log::write(&format!("weapon {:08X} refused", now.weapon));
        return t.say("Le jeu a refuse cette arme");
    }
    state.giving = Some(now);
}

unsafe fn remove_car(api: &Api, car: Entity) {
    if api.call(DOES_ENTITY_EXIST, &[E(car)])[0] & 0xFF != 0 {
        api.call(SET_ENTITY_AS_MISSION_ENTITY, &[E(car), I(1), I(1)]);
        let mut reference = Out(car);
        api.call(DELETE_VEHICLE, &[I(reference.0.as_mut_ptr() as u64)]);
    }
}

unsafe fn fire_car(api: &Api, state: &mut State, direction: [f32; 3]) {
    let at = position(api, ped(api));
    let from = [0, 1, 2].map(|i| at[i] + direction[i] * 7.0 + if i == 2 { 0.8 } else { 0.0 });
    let model = match state.model {
        0 => {
            let all = crate::data::vehicles();
            let random = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.subsec_nanos() as usize);
            all[random % all.len()].2
        }
        model => model,
    };
    let heading = (-direction[0]).atan2(direction[1]);
    if let Some(car) = api.spawn_vehicle(model, from, heading) {
        api.call(SET_ENTITY_VISIBLE, &[E(car), I(1)]);
        api.call(SET_ENTITY_VELOCITY, &[E(car), pack(direction.map(|d| d * 80.0))]);
        state.cars.push_back((car, Instant::now()));
    }
}

unsafe fn health(api: &Api, who: Entity) -> i64 {
    api.call(GET_ENTITY_HEALTH, &[E(who)])[0] as u32 as i32 as i64
}

unsafe fn wound(api: &Api, who: Entity, health: i64) {
    api.call(SET_ENTITY_HEALTH, &[E(who), I(health.max(0) as u64), E(ped(api)), I(0), I(0)]);
}

unsafe fn alive_ped(api: &Api, who: Entity) -> bool {
    who != [0; 2] && who != ped(api) && api.call(IS_ENTITY_A_PED, &[E(who)])[0] & 0xFF != 0
        && api.call(IS_PED_DEAD_OR_DYING, &[E(who), I(1)])[0] & 0xFF == 0
}

/// The characters around the player, from the game's own list.
unsafe fn nearby(api: &Api) -> Vec<Entity> {
    let mut buffer = Out::default();
    api.call(GET_PED_NEARBY_PEDS, &[E(ped(api)), I(buffer.0.as_mut_ptr() as u64), I(-1i64 as u64)]);
    // The game answers with one of its arrays: count at 0x10, entities of 16 bytes from 0x28.
    let array = std::ptr::read_volatile(&buffer.0[0]);
    if array == 0 {
        return Vec::new();
    }
    let count = crate::rob::read::<u64>(array + 0x10);
    if count > 512 {
        return Vec::new();
    }
    (0..count).map(|i| crate::rob::read::<[u64; 2]>(array + 0x28 + i * 16))
        .filter(|&e| e != [0; 2] && api.call(DOES_ENTITY_EXIST, &[E(e)])[0] & 0xFF != 0).collect()
}

/// How far a point is from the crosshair: 1 is dead centre.
fn centred(from: [f32; 3], direction: [f32; 3], at: [f32; 3]) -> f32 {
    let to = [0, 1, 2].map(|i| at[i] - from[i]);
    let length = to.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.001);
    (0..3).map(|i| to[i] * direction[i]).sum::<f32>() / length
}

/// The living, visible character closest to the crosshair, within about 15 degrees.
unsafe fn lock(api: &Api, direction: [f32; 3]) -> Option<(Entity, [f32; 3])> {
    let from = camera(api).0;
    let me = ped(api);
    let mut best: Option<(f32, Entity, [f32; 3])> = None;
    for other in nearby(api) {
        let mut at = position(api, other);
        at[2] += 0.5;
        let score = centred(from, direction, at);
        if score > 0.965 && best.is_none_or(|b| score > b.0) && alive_ped(api, other)
            && api.call(HAS_ENTITY_CLEAR_LOS_TO_ENTITY, &[E(me), E(other), I(0), I(0)])[0] & 0xFF != 0
        {
            best = Some((score, other, at));
        }
    }
    best.map(|b| (b.1, b.2))
}

unsafe fn bullet(api: &Api, to: [f32; 3], direction: [f32; 3]) {
    let me = ped(api);
    let weapon = crate::rob::weapon(api, me);
    if weapon == 0 {
        return;
    }
    let at = position(api, me);
    let from = [0, 1, 2].map(|i| at[i] + direction[i] + if i == 2 { 0.6 } else { 0.0 });
    api.call(SHOOT_SINGLE_BULLET_BETWEEN_COORDS, &[pack(from), pack(to), I(40), I(1), I(weapon as u64), E(me),
        I(1), F(-1.0), I(0)]);
}

/// Wounds taken by the watched character shortly after a shot are multiplied.
unsafe fn multiply(api: &Api, state: &mut State, factor: i64, aimed: Entity, shooting: bool) {
    if let Some(watch) = state.watch.as_mut() {
        let now = health(api, watch.ped);
        if now < watch.health && Instant::now() < watch.until {
            let total = now - (watch.health - now) * (factor - 1);
            wound(api, watch.ped, total);
            watch.health = total.max(0);
            return;
        }
        watch.health = now;
        if Instant::now() < watch.until {
            if shooting && watch.ped == aimed {
                watch.until = Instant::now() + Duration::from_millis(300);
            }
            return;
        }
    }
    state.watch = alive_ped(api, aimed).then(|| Watch {
        ped: aimed,
        health: health(api, aimed),
        until: Instant::now() + Duration::from_millis(if shooting { 300 } else { 0 }),
    });
}

unsafe fn shoot(api: &Api, state: &mut State) {
    let me = ped(api);
    if state.effects == [false; EFFECTS] {
        return;
    }
    let shooting = api.call(IS_PED_SHOOTING, &[E(me)])[0] & 0xFF != 0;
    if shooting {
        state.last_fired = Some(Instant::now());
    }
    let on = |e: Effect| state.effects[e as usize];
    let (aimbot, kill, cars) = (on(Effect::Aimbot), on(Effect::Kill), on(Effect::Cars));
    let factor = DAMAGE.iter().find(|d| on(d.0)).map_or(1, |d| d.1);
    let size = if on(Effect::BigExplosive) { 8.0 } else if on(Effect::Explosive) { 2.0 } else { 0.0 };
    // Extra bullets while the button stays down and the weapon has just fired.
    let rapid = on(Effect::Rapid) && GetAsyncKeyState(VK_LBUTTON as i32) < 0
        && state.last_fired.is_some_and(|at| at.elapsed().as_secs_f32() < 0.4)
        && state.last_extra.is_none_or(|at| at.elapsed().as_secs_f32() > 0.05);
    if !shooting && !rapid && factor == 1 {
        return;
    }
    let Some(mut aim) = crate::context::aim(api, 250.0) else { return };
    let mut locked = None;
    if aimbot && (shooting || rapid) {
        if let Some((target, at)) = lock(api, aim.direction) {
            (aim.entity, aim.at, aim.hit, locked) = (target, at, true, Some(target));
        }
    }
    if factor > 1 {
        multiply(api, state, factor, aim.entity, shooting || rapid);
    }
    if rapid {
        state.last_extra = Some(Instant::now());
        bullet(api, aim.at, aim.direction);
    }
    if !shooting {
        return;
    }
    if alive_ped(api, aim.entity) {
        if kill {
            wound(api, aim.entity, 0);
        } else if let Some(target) = locked {
            // The real bullet went where the camera looks: the hit is given to the target instead.
            let max = api.call(GET_ENTITY_MAX_HEALTH, &[E(target), I(0)])[0] as u32 as i64;
            wound(api, target, health(api, target) - (max / 4).max(25) * factor);
        }
    }
    let waited = |seconds| state.last_shot.is_none_or(|at| at.elapsed().as_secs_f32() > seconds);
    if !waited(if cars { 1.0 } else { 0.15 }) {
        return;
    }
    let from = position(api, me);
    let away = [0, 1, 2].map(|i| (aim.at[i] - from[i]).powi(2)).iter().sum::<f32>().sqrt();
    // Never right next to you.
    if size > 0.0 && aim.hit && away > 4.0 + size {
        api.call(ADD_EXPLOSION, &[pack(aim.at), I(2), F(size), I(1), I(0), F(1.0)]);
        state.last_shot = Some(Instant::now());
    }
    if cars {
        state.last_shot = Some(Instant::now());
        fire_car(api, state, aim.direction);
    }
}

/// Every frame. `menu` is true while the context menu is open.
pub unsafe fn tick(api: &Api, t: &mut Trainer, menu: bool) {
    let mut state = STATE.lock().unwrap();
    if let Some(car) = vehicle(api) {
        state.model = api.call(GET_ENTITY_MODEL, &[E(car)])[0];
    }
    deliver(api, t, &mut state);
    if !menu {
        shoot(api, &mut state);
    }
    while state.cars.front().is_some_and(|c| c.1.elapsed().as_secs_f32() > 10.0 || state.cars.len() > 12) {
        let Some((car, _)) = state.cars.pop_front() else { break };
        remove_car(api, car);
    }
}

/// Before the program leaves the game.
pub unsafe fn clear(api: &Api) {
    let mut state = STATE.lock().unwrap();
    state.effects = [false; EFFECTS];
    state.watch = None;
    state.queue.clear();
    while let Some((car, _)) = state.cars.pop_front() {
        remove_car(api, car);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crosshair_prefers_what_is_ahead() {
        let ahead = centred([0.0; 3], [0.0, 1.0, 0.0], [0.1, 10.0, 0.0]);
        assert!(ahead > 0.999 && ahead > centred([0.0; 3], [0.0, 1.0, 0.0], [3.0, 10.0, 0.0]));
        assert!(centred([0.0; 3], [0.0, 1.0, 0.0], [0.0, -10.0, 0.0]) < 0.0);
    }

    #[test]
    fn the_table_reads_and_twins_are_numbered() {
        assert!(table().count() > 250);
        let list = sorted(vec![(1, "Wrench", 10), (2, "Wrench", 10), (3, "Pistol", 0), (4, "Thing", 99)]);
        let names: Vec<_> = list.iter().map(|w| (w.group, w.name)).collect();
        assert_eq!(names, [("Pistolets", "Pistol"), ("Melee", "Wrench"), ("Melee", "Wrench #2"), (OTHER, "Thing")]);
    }
}
