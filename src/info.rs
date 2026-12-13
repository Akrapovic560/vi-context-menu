//! Lines of the header about the condition of what is pointed at.

use crate::lang::tr;
use crate::natives::*;
use crate::vicehook::{Api, Arg::*, Entity};

const SALE_VALUES: &str = include_str!("../data/sale_values.txt");

/// Tracker parts, weakest first: basic, integrated, advanced, military, and one whose name is unknown.
const TRACKERS: [(u32, &str); 5] = [(0x8BC8_BE8D, "basique"), (0x3A40_2C7E, "integre"), (0xBCD8_A25F, "avance"),
    (0x6CFD_DD3E, "militaire"), (0x2147_F71C, "present")];

/// (model, sale value, lowest seen, registration cost)
fn prices() -> impl Iterator<Item = (&'static str, u32, Option<u32>, u32)> {
    SALE_VALUES.lines().filter(|l| !l.starts_with('#')).filter_map(|line| {
        let mut f = line.trim().split('|');
        Some((f.next()?, f.next()?.parse().ok()?, f.next()?.parse().ok(), f.next()?.parse().ok()?))
    })
}

unsafe fn number(api: &Api, id: u64, args: &[crate::vicehook::Arg]) -> i32 {
    api.call(id, args)[0] as u32 as i32
}

unsafe fn yes(api: &Api, id: u64, args: &[crate::vicehook::Arg]) -> bool {
    api.call(id, args)[0] & 0xFF != 0
}

unsafe fn health(api: &Api, e: Entity) -> Option<String> {
    let max = number(api, GET_ENTITY_MAX_HEALTH, &[E(e), I(0)]);
    let now = number(api, GET_ENTITY_HEALTH, &[E(e)]);
    (max > 0).then(|| format!("{} {} / {}", tr("Vie"), now.max(0), max))
}

/// Vehicle parts are rated out of 1000.
unsafe fn percent(api: &Api, id: u64, e: Entity) -> i32 {
    (f32::from_bits(api.call(id, &[E(e)])[0] as u32) / 10.0).clamp(0.0, 100.0).round() as i32
}

pub unsafe fn ped(api: &Api, e: Entity, lines: &mut Vec<String>) {
    let mut first = health(api, e).unwrap_or_default();
    if yes(api, IS_PED_DEAD_OR_DYING, &[E(e), I(1)]) {
        first = format!("{}   {first}", tr("Mort"));
    }
    lines.push(first);
}

pub unsafe fn object(api: &Api, e: Entity, lines: &mut Vec<String>) {
    lines.extend(health(api, e));
}

/// Fitted parts, read from the game's array of hashes.
unsafe fn tracker(api: &Api, car: Entity) -> Option<&'static str> {
    #[repr(C, align(16))]
    struct Out([u64; 8]);
    let mut out = Out([0; 8]);
    api.call(GET_MOD_ITEMS_ON_VEHICLE, &[E(car), I(out.0.as_mut_ptr() as u64)]);
    let array = out.0[0];
    let count = crate::rob::read::<u64>(array.wrapping_add(0x10));
    if array == 0 || count == 0 || count > 1024 {
        return None; // the parts cannot be read
    }
    let fitted = (0..count).map(|i| crate::rob::read::<u32>(array + 0x28 + i * 4));
    let found = fitted.filter_map(|item| TRACKERS.iter().find(|t| t.0 == item)).last();
    Some(found.map_or("aucun detecte", |t| t.1))
}

pub unsafe fn vehicle(api: &Api, car: Entity, model: u64, lines: &mut Vec<String>) {
    lines.push(format!("{} {}%   {} {}%   {} {}%", tr("Moteur"), percent(api, GET_VEHICLE_ENGINE_HEALTH, car),
        tr("Caisse"), percent(api, GET_VEHICLE_BODY_HEALTH, car),
        tr("Reservoir"), percent(api, GET_VEHICLE_PETROL_TANK_HEALTH, car)));
    let burst = (0..6).filter(|&w| yes(api, IS_VEHICLE_TYRE_BURST, &[E(car), I(w), I(0)])).count();
    let lock = if number(api, GET_VEHICLE_DOOR_LOCK_STATUS, &[E(car)]) >= 2 { "Verrouillee" } else { "Ouverte" };
    let mut state = format!("{}   {} {burst}", tr(lock), tr("Pneus creves"));
    if yes(api, IS_VEHICLE_ALARM_ACTIVATED, &[E(car)]) {
        state += &format!("   {}", tr("Alarme !"));
    }
    if yes(api, IS_VEHICLE_STOLEN, &[E(car)]) {
        state += &format!("   {}", tr("Volee"));
    }
    if crate::engine::killed(car) {
        state += &format!("   {}", tr("Moteur tue"));
    }
    lines.push(state);
    if let Some(level) = tracker(api, car) {
        lines.push(format!("{} : {}", tr("Traceur"), tr(level)));
    }
    let price = prices().find(|p| crate::data::model_key(p.0) == model);
    match price {
        Some((_, sale, low, register)) => {
            let low = low.map_or(String::new(), |l| format!(" ({} {l} $)", tr("mini")));
            lines.push(format!("WAiNK : {} ~{sale} ${low}", tr("revente")));
            lines.push(format!("{} ~{register} $", tr("Immatriculation")));
        }
        None => lines.push(format!("WAiNK : {}", tr("prix inconnu"))),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_price_is_for_a_known_vehicle() {
        let known: Vec<u64> = crate::data::vehicles().iter().map(|v| v.2).collect();
        assert!(super::prices().count() > 90);
        for price in super::prices() {
            assert!(known.contains(&crate::data::model_key(price.0)), "{}", price.0);
        }
    }
}
