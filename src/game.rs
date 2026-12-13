//! Petites operations sur le jeu (depuis le thread des scripts uniquement).
use crate::natives::*;
use crate::vicehook::{Api, Arg::{self, E, F, I}, Entity};
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

pub unsafe fn ped(api: &Api) -> Entity {
    api.call(PLAYER_PED_ID, &[])
}

pub unsafe fn vehicle(api: &Api) -> Option<Entity> {
    let ped = ped(api);
    Some(api.call(GET_VEHICLE_PED_IS_USING, &[E(ped), I(0)])).filter(|&v| v != [0; 2])
}

/// La voiture si on est dedans, sinon le personnage.
pub unsafe fn body(api: &Api) -> Entity {
    vehicle(api).unwrap_or_else(|| ped(api))
}

/// Vecteur du jeu : x et y dans la premiere cellule, z dans la seconde.
pub fn unpack(v: [u64; 2]) -> [f32; 3] {
    [f32::from_bits(v[0] as u32), f32::from_bits((v[0] >> 32) as u32), f32::from_bits(v[1] as u32)]
}

pub fn pack(v: [f32; 3]) -> Arg {
    E([v[0].to_bits() as u64 | (v[1].to_bits() as u64) << 32, v[2].to_bits() as u64])
}

pub unsafe fn position(api: &Api, e: Entity) -> [f32; 3] {
    unpack(api.call(GET_ENTITY_COORDS, &[E(e), I(1)]))
}

pub unsafe fn place(api: &Api, e: Entity, at: [f32; 3]) {
    api.call(SET_ENTITY_COORDS, &[E(e), pack(at), I(0), I(0), I(0), I(0), F(-1.0)]);
}

#[repr(C, align(16))]
struct Cell([f32; 4]);

/// Hauteur du sol sous `at`, si le jeu a charge l'endroit.
pub unsafe fn ground(api: &Api, at: [f32; 3]) -> Option<f32> {
    let mut z = Cell([0.0; 4]);
    let mut normal = Cell([0.0; 4]);
    let found = api.call(GET_GROUND_Z,
        &[pack(at), I(z.0.as_mut_ptr() as u64), I(normal.0.as_mut_ptr() as u64)]);
    (found[0] & 0xFF != 0).then(|| std::ptr::read_volatile(z.0.as_ptr()))
}

pub unsafe fn waypoint(api: &Api) -> Option<[f32; 3]> {
    if api.call(IS_WAYPOINT_ACTIVE, &[])[0] & 0xFF == 0 {
        return None;
    }
    Some(unpack(api.call(GET_WAYPOINT_COORDS, &[])))
}

/// Teleportation lointaine : le joueur reste fige en hauteur le temps de trouver le sol.
pub struct Landing {
    entity: Entity,
    x: f32,
    y: f32,
    frame: u32,
}

const HEIGHTS: [f32; 6] = [30.0, 80.0, 150.0, 300.0, 600.0, 1000.0];
const FRAMES_PER_HEIGHT: u32 = 45;

impl Landing {
    pub unsafe fn start(api: &Api, x: f32, y: f32) -> Self {
        let entity = body(api);
        api.call(FREEZE_ENTITY_POSITION, &[E(entity), I(1)]);
        Self { entity, x, y, frame: 0 }
    }

    /// Une image. `Some(true)` : pose au sol, `Some(false)` : sol introuvable.
    pub unsafe fn step(&mut self, api: &Api) -> Option<bool> {
        let step = (self.frame / FRAMES_PER_HEIGHT) as usize;
        let height = *HEIGHTS.get(step).unwrap_or(&150.0);
        let at = [self.x, self.y, height];
        place(api, self.entity, at);
        self.frame += 1;
        let done = match ground(api, at) {
            Some(z) => {
                place(api, self.entity, [self.x, self.y, z + 1.0]);
                true
            }
            None if step >= HEIGHTS.len() => false,
            None => return None,
        };
        api.call(FREEZE_ENTITY_POSITION, &[E(self.entity), I(0)]);
        Some(done)
    }
}

/// Unite des angles de camera : 0 inconnue, 1 degres, 2 radians. VI mesure les caps en radians.
static UNITS: AtomicU8 = AtomicU8::new(0);

fn direction(pitch: f32, yaw: f32) -> [f32; 3] {
    [-yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()]
}

/// Position, inclinaison et cap (en radians) de la camera affichee.
pub unsafe fn camera(api: &Api) -> ([f32; 3], f32, f32) {
    let at = unpack(api.call(GET_CAM_COORD, &[]));
    let rot = unpack(api.call(GET_CAM_ROT, &[I(2)]));
    // La camera regarde le personnage : on garde l'unite qui le confirme.
    let target = position(api, body(api));
    let to = [target[0] - at[0], target[1] - at[1], target[2] + 0.4 - at[2]];
    let length = to.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 1.0 {
        let score = |d: [f32; 3]| (d[0] * to[0] + d[1] * to[1] + d[2] * to[2]) / length;
        let degrees = score(direction(rot[0].to_radians(), rot[2].to_radians()));
        let radians = score(direction(rot[0], rot[2]));
        if (degrees - radians).abs() > 0.3 && degrees.max(radians) > 0.8 {
            let found = if radians > degrees { 2 } else { 1 };
            if UNITS.swap(found, SeqCst) != found {
                crate::log::write(if found == 2 { "angles de camera en radians" } else { "angles de camera en degres" });
            }
        }
    }
    if UNITS.load(SeqCst) == 1 {
        (at, rot[0].to_radians(), rot[2].to_radians())
    } else {
        (at, rot[0], rot[2])
    }
}

