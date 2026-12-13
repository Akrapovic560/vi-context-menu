//! "Kill engine": the vehicle cannot drive any more, without being damaged.

use crate::natives::*;
use crate::vicehook::{Api, Arg::*, Entity};
use std::sync::Mutex;

/// Vehicles whose engine the player killed.
static KILLED: Mutex<Vec<Entity>> = Mutex::new(Vec::new());

pub fn killed(car: Entity) -> bool {
    KILLED.lock().unwrap().contains(&car)
}

unsafe fn hold(api: &Api, car: Entity) {
    api.call(SET_VEHICLE_UNDRIVEABLE, &[E(car), I(1)]);
    // off, at once, and no automatic restart
    api.call(SET_VEHICLE_ENGINE_ON, &[E(car), I(0), I(1), I(1)]);
}

pub unsafe fn kill(api: &Api, car: Entity) {
    let mut list = KILLED.lock().unwrap();
    if !list.contains(&car) {
        list.push(car);
    }
    drop(list);
    hold(api, car);
}

pub unsafe fn restore(api: &Api, car: Entity) {
    KILLED.lock().unwrap().retain(|&c| c != car);
    api.call(SET_VEHICLE_UNDRIVEABLE, &[E(car), I(0)]);
    api.call(SET_VEHICLE_ENGINE_ON, &[E(car), I(1), I(1), I(0)]);
}

/// Every frame: a driver or the game may try to start it again.
pub unsafe fn tick(api: &Api) {
    let cars = {
        let mut list = KILLED.lock().unwrap();
        list.retain(|&c| api.call(DOES_ENTITY_EXIST, &[E(c)])[0] & 0xFF != 0);
        list.clone()
    };
    for car in cars {
        hold(api, car);
    }
}

/// On eject, nothing stays broken.
pub unsafe fn restore_all(api: &Api) {
    let cars = KILLED.lock().unwrap().clone();
    for car in cars {
        restore(api, car);
    }
}
