//! Taking a character's weapon and cash.
//!
//! GTA VI has no script function that pays the player or adds a weapon to their inventory, so both go through the
//! game's own code. The addresses and the method come from Kerosene (MIT, see THIRD-PARTY-NOTICES.md) and are only
//! valid for one build: nothing is called unless the build and the first bytes of every function match.

use crate::context::Out;
use crate::natives::*;
use crate::trainer::Trainer;
use crate::vicehook::{Api, Arg::*, Entity};
use std::arch::asm;
use std::ffi::c_void;
use std::sync::Mutex;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;

const BUILD: u32 = 1_794_606_036; // Xbox Series 1.0.2.1
const IMAGE_SIZE: u32 = 0x0B06_D000;
const UNARMED: u32 = 0xA271_9263;
const CASH_ITEM: u32 = 0x7C40_7083; // joaat("currency_cash")
const PAY_REASON: u32 = 0xBC94_03C8;
/// The most the game's wallet holds.
const WALLET_CAP: i64 = 20_000;

const PED_ENTITY: usize = 0x0526_E340;
const ENTITY_FROM_HANDLE: usize = 0x050A_B0D0;
const INVENTORY_READY: usize = 0x0012_9270;
const INVENTORY_CASH: usize = 0x00B7_CA10;
const PAY: usize = 0x011F_C930;
const NO_TRANSACTION: usize = 0x0AB3_CD80;
const PIN: usize = 0x0381_A110;
const UNPIN: usize = 0x0205_D410;
const TASK_TYPE: u64 = 0xB160_382E_3F59_FF92;

const SIGNATURES: [(usize, [u8; 12]); 7] = [
    (PED_ENTITY, [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85]),
    (ENTITY_FROM_HANDLE, [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x17, 0x00, 0x00, 0x00, 0x48, 0x85, 0xC0]),
    (INVENTORY_READY, [0x48, 0x89, 0xD0, 0x48, 0x85, 0xD2, 0x74, 0x0A, 0x89, 0xCA, 0x48, 0x89]),
    (INVENTORY_CASH, [0x48, 0x85, 0xC9, 0x74, 0x10, 0xBA, 0x83, 0x70, 0x40, 0x7C, 0x41, 0xB8]),
    (PAY, [0x4D, 0x85, 0xC9, 0x0F, 0x8F, 0xA7, 0x7E, 0xCC, 0x01, 0x8B, 0x05, 0x41]),
    (PIN, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC]),
    (UNPIN, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC]),
];

fn readable(address: u64, size: usize) -> bool {
    if address < 0x10000 || address.checked_add(size as u64).is_none() {
        return false;
    }
    let mut page = address & !0xFFF;
    while page < address + size as u64 {
        unsafe {
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(page as *const c_void, &mut info, size_of_val(&info)) == 0 || info.State != MEM_COMMIT
                || info.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 || info.Protect & 0xEE == 0
            {
                return false;
            }
        }
        page += 0x1000;
    }
    true
}

pub(crate) fn read<T: Copy + Default>(address: u64) -> T {
    if !readable(address, size_of::<T>()) {
        return T::default();
    }
    unsafe { std::ptr::read_unaligned(address as *const T) }
}

/// Start of the game's image, if it is the build the addresses are for.
fn game() -> Option<u64> {
    static BASE: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *BASE.get_or_init(check)
}

fn check() -> Option<u64> {
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
    let pe = base + read::<u32>(base + 0x3C) as u64;
    let same_build = read::<u32>(pe + 8) == BUILD && read::<u32>(pe + 0x50) == IMAGE_SIZE;
    let same_code = same_build && SIGNATURES.iter().all(|(rva, bytes)| read::<[u8; 12]>(base + *rva as u64) == *bytes);
    same_code.then_some(base)
}

// ---- cash ----------------------------------------------------------------------------------------

struct Purse {
    inventory: u64,
    query: u64,
}

unsafe fn purse(base: u64, who: Entity) -> Option<Purse> {
    #[repr(C, align(16))]
    struct Reference(Entity);
    let entity_of: unsafe extern "system" fn(*const Reference) -> u64 =
        std::mem::transmute(base as usize + PED_ENTITY);
    let from_handle: unsafe extern "system" fn(u32) -> u64 =
        std::mem::transmute(base as usize + ENTITY_FROM_HANDLE);
    let entity = entity_of(&Reference(who));
    let handle = read::<u32>(entity + 0x9C);
    if handle == 0 {
        return None;
    }
    let inventory = from_handle(handle);
    let query = read::<u64>(inventory + 0x198);
    (readable(inventory, 0x200) && readable(query, 8)).then_some(Purse { inventory, query })
}

unsafe fn inventory_cash(base: u64, purse: &Purse) -> i64 {
    let get: unsafe extern "system" fn(u64) -> i64 = std::mem::transmute(base as usize + INVENTORY_CASH);
    let cash = get(purse.inventory);
    if (0..=WALLET_CAP * 1000).contains(&cash) { cash } else { 0 }
}

/// Pays `amount` dollars into the player's wallet. Returns what was actually paid.
unsafe fn pay(api: &Api, amount: i64) -> Result<i64, &'static str> {
    let base = game().ok_or("Version du jeu non prise en charge")?;
    let me = crate::game::ped(api);
    let purse = purse(base, me).ok_or("Ce personnage n'a pas de porte-monnaie")?;
    let amount = amount.min(WALLET_CAP - inventory_cash(base, &purse));
    if amount < 1 {
        return Err("Porte-monnaie plein");
    }
    let ready: unsafe extern "system" fn(u32, u64) -> u32 = std::mem::transmute(base as usize + INVENTORY_READY);
    if ready(read(purse.inventory + 0x0C), read(purse.inventory + 0x10)) == 0 {
        return Err("L'inventaire n'est pas pret");
    }
    let pay: unsafe extern "system" fn(u64, *mut u32, u32, i64, u32, *const u8) =
        std::mem::transmute(base as usize + PAY);
    let none = read::<u32>(base + NO_TRANSACTION as u64);
    let (mut transaction, flags) = (none, 0u8);
    pay(purse.query, &mut transaction, CASH_ITEM, amount, PAY_REASON, &flags);
    if transaction == none {
        return Err("Le jeu a refuse le paiement");
    }
    Ok(amount)
}

/// Cash a character carries (script field, else the cash of their inventory).
pub unsafe fn cash(api: &Api, who: Entity) -> i64 {
    let carried = api.call(GET_PED_MONEY, &[E(who)])[0] as u32 as i32 as i64;
    if carried > 0 {
        return carried.min(WALLET_CAP);
    }
    match game() {
        Some(base) => purse(base, who).map_or(0, |p| inventory_cash(base, &p)).min(WALLET_CAP),
        None => 0,
    }
}

/// Weapon in the character's hands, else the best one they carry. 0 = none.
pub unsafe fn weapon(api: &Api, who: Entity) -> u32 {
    let mut held = Out::default();
    api.call(GET_CURRENT_PED_WEAPON, &[E(who), I(held.0.as_mut_ptr() as u64), I(0), I(0)]);
    let mut hash = held.0[0] as u32;
    if hash == 0 || hash == UNARMED {
        hash = api.call(GET_BEST_PED_WEAPON, &[E(who), I(0), I(0)])[0] as u32;
    }
    if hash == UNARMED { 0 } else { hash }
}

// ---- weapon into the player's inventory ----------------------------------------------------------

#[cfg(target_arch = "x86_64")]
fn thread_block(slot: u64) -> u64 {
    let slots: u64;
    unsafe { asm!("mov {}, gs:[0x58]", out(reg) slots, options(nostack, readonly)) };
    read(slots + slot * 8)
}

/// The game script program that task objects are created in, and the TLS slot it was found through.
unsafe fn program(base: u64) -> Option<(u64, u64)> {
    let inside = |p: u64| p >= base && p < base + IMAGE_SIZE as u64;
    // 16 is the usual slot; the others are tried if the game moved it.
    std::iter::once(16).chain(0..128).find_map(|slot| {
        let context = read::<u64>(thread_block(slot).wrapping_add(0x1478));
        let table = read::<u64>(context);
        let function = if inside(table) { read::<u64>(table + 0x20) } else { 0 };
        if !inside(function) {
            return None;
        }
        let get: unsafe extern "system" fn(u64) -> u64 = std::mem::transmute(function as usize);
        let program = get(context);
        let count = read::<u32>(program + 0x144);
        ((1..=64).contains(&count) && readable(read(program + 0x148), 24)).then_some((program, slot))
    })
}

/// Index of the task type the give function needs.
fn task_token(program: u64) -> Option<u64> {
    let table = read::<u64>(program + 0x148);
    for i in 0..read::<u32>(program + 0x144).min(64) as u64 {
        let entry = table + i * 24;
        let records = read::<u64>(read::<u64>(entry) + 0x30);
        let (first, end) = (read::<u32>(entry + 0x10), read::<u32>(entry + 0x14));
        if records == 0 || end <= first || end - first > 200_000 {
            continue;
        }
        let found = (first..end).find(|&t| read::<u64>(records + (t - first) as u64 * 136 + 0x10) == TASK_TYPE);
        if let Some(token) = found {
            return Some(token as u64);
        }
    }
    None
}

/// A running give: the task is held until the game says it is done.
pub(crate) struct Give {
    holder: [u64; 4],
    slot: u64,
}

/// `swap`: when there is no room, replace the weapon of the same kind.
pub(crate) unsafe fn give(api: &Api, weapon: u32, swap: bool) -> Option<Give> {
    let base = game()?;
    let (program, slot) = program(base)?;
    let token = task_token(program)?;
    let me = crate::game::ped(api);
    let fit: u64 = if swap { 1 | (2 << 32) } else { 0 };
    let task = api.call(VI_GIVE_ITEM_TO_PED_ASYNC, &[E(me), I(0), I(0), I(weapon as u64),
        I(1 | (0xFFFF_FFFF << 32)), I(0xE4DF_46D5 << 32), I(fit), I(0), I(token)])[0];
    if !readable(task, 0x40) {
        return None;
    }
    let pin: unsafe extern "system" fn(*mut u64, u64) = std::mem::transmute(base as usize + PIN);
    let mut give = Give { holder: [0; 4], slot };
    pin(give.holder.as_mut_ptr(), task);
    Some(give)
}

/// Releases the task once the game has finished it.
pub(crate) unsafe fn done(give: &mut Give) -> bool {
    let handle = give.holder[0] as u32;
    if handle == 0 {
        return true;
    }
    let heap = read::<u64>(thread_block(give.slot) + 0x1470);
    let slots = read::<u64>(heap + 0x1610);
    let stride = read::<u32>(heap + 0x161C) as u64;
    let object = read::<u64>(slots + ((handle >> 4) & 0x00FF_FFFF) as u64 * stride) & 0x00FF_FFFF_FFFF_FFFF;
    if (read::<u64>(object + 0x10) >> 16) & 0xFF < 5 {
        return false;
    }
    if let Some(base) = game() {
        let unpin: unsafe extern "system" fn(*mut u64, u64) = std::mem::transmute(base as usize + UNPIN);
        unpin(give.holder.as_mut_ptr(), 0);
    }
    true
}

// ---- the theft, one step per frame ---------------------------------------------------------------

struct Theft {
    from: Entity,
    weapon: u32,
    /// The weapon once on the ground: removed only when the player really has it.
    dropped: Entity,
    give: Option<Give>,
    swapped: bool,
    frames: u32,
}

#[derive(Default)]
struct State {
    theft: Option<Theft>,
    /// (character, cash taken, weapon taken), so nobody is robbed twice.
    robbed: Vec<(Entity, bool, bool)>,
}

static STATE: Mutex<State> = Mutex::new(State { theft: None, robbed: Vec::new() });

fn mark(who: Entity, cash: bool, weapon: bool) {
    let robbed = &mut STATE.lock().unwrap().robbed;
    match robbed.iter_mut().find(|r| r.0 == who) {
        Some(r) => (r.1, r.2) = (r.1 || cash, r.2 || weapon),
        None => robbed.push((who, cash, weapon)),
    }
}

/// (cash, weapon) still to be taken from `who`.
pub unsafe fn loot(api: &Api, who: Entity) -> (i64, u32) {
    let taken = STATE.lock().unwrap().robbed.iter().find(|r| r.0 == who).map_or((false, false), |r| (r.1, r.2));
    (if taken.0 { 0 } else { cash(api, who) }, if taken.1 { 0 } else { weapon(api, who) })
}

pub unsafe fn take_cash(api: &Api, t: &mut Trainer, from: Entity) {
    let (amount, _) = loot(api, from);
    if amount < 1 {
        return t.say("Pas d'argent sur lui");
    }
    match pay(api, amount) {
        Ok(paid) => {
            api.call(SET_PED_MONEY, &[E(from), I(0)]);
            mark(from, true, false);
            crate::log::write(&format!("stole {paid} $"));
            t.say(format!("+{paid} $"));
        }
        Err(why) => {
            crate::log::write(&format!("cash: {why}"));
            t.say(why);
        }
    }
}

pub unsafe fn take_weapon(api: &Api, t: &mut Trainer, from: Entity) {
    let (_, weapon) = loot(api, from);
    if weapon == 0 {
        return t.say("Il n'a pas d'arme");
    }
    if STATE.lock().unwrap().theft.is_some() {
        return;
    }
    // It has to be in their hands to leave them.
    api.call(SET_CURRENT_PED_WEAPON, &[E(from), I(weapon as u64), I(1), I(0), I(0), I(0), I(0)]);
    STATE.lock().unwrap().theft =
        Some(Theft { from, weapon, dropped: [0; 2], give: None, swapped: false, frames: 0 });
}

/// Moves the running theft forward; called every frame.
pub unsafe fn tick(api: &Api, t: &mut Trainer) {
    let Some(mut theft) = STATE.lock().unwrap().theft.take() else { return };
    theft.frames += 1;
    let me = crate::game::ped(api);
    let weapon = theft.weapon as u64;
    if theft.frames < 3 {
    } else if theft.frames == 3 {
        theft.dropped = api.call(MAKE_PED_DROP_WEAPON, &[E(theft.from), I(1), I(0), I(0), I(0)]);
        theft.give = give(api, theft.weapon, false);
    } else {
        let has = api.call(IS_PED_CARRYING_WEAPON, &[E(me), I(weapon)])[0] & 0xFF != 0;
        let finished = theft.give.as_mut().is_none_or(|g| done(g));
        if has && finished {
            if theft.dropped != [0; 2] {
                api.call(SET_ENTITY_AS_MISSION_ENTITY, &[E(theft.dropped), I(1), I(1)]);
                let mut reference = Out(theft.dropped);
                api.call(DELETE_ENTITY, &[I(reference.0.as_mut_ptr() as u64)]);
            }
            let ammo = api.call(GET_PED_AMMO_TYPE_FROM_WEAPON, &[E(me), I(weapon)])[0] & 0xFFFF_FFFF;
            if ammo != 0 && (api.call(GET_PED_AMMO_BY_TYPE, &[E(me), I(ammo)])[0] as u32 as i32) < 60 {
                api.call(SET_PED_AMMO_BY_TYPE, &[E(me), I(ammo), I(60), I(0)]);
            }
            api.call(SET_CURRENT_PED_WEAPON, &[E(me), I(weapon), I(1), I(0), I(0), I(0), I(0)]);
            mark(theft.from, false, true);
            crate::log::write(&format!("took weapon {:08X}", theft.weapon));
            return t.say("Arme volee");
        }
        if finished && !theft.swapped && theft.frames > 20 {
            // No room for it: replace the weapon of the same kind.
            theft.swapped = true;
            theft.give = give(api, theft.weapon, true);
        }
        if theft.frames > 120 {
            mark(theft.from, false, true);
            crate::log::write(&format!("weapon {:08X} not received", theft.weapon));
            return t.say("Arme tombee au sol : ramasse-la");
        }
    }
    STATE.lock().unwrap().theft = Some(theft);
}
