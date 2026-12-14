//! Menu contextuel : maintenir une touche, viser au curseur, cliquer, agir.
use crate::game::*;
use crate::items::{Action, Setting, Switch, ACCENTS};
use crate::keys;
use crate::natives::*;
use crate::scroll::View;
use crate::overlay;
use std::sync::atomic::Ordering::SeqCst;
use crate::trainer::Trainer;
use crate::weapons::Effect;
use crate::vicehook::{Align, Api, Arg::{self, E, F, I}, Entity};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Me,
    Ped,
    Vehicle,
    Object,
    World,
}

#[derive(Clone, Copy)]
struct Target {
    kind: Kind,
    entity: Entity,
    /// Point touche par le rayon.
    at: [f32; 3],
    distance: f32,
    part: usize,
    dead: bool,
    seated: bool,
    /// Le vehicule dans lequel est le joueur.
    mine: bool,
    model: u64,
    tag: Option<Tag>,
    /// Ce qu un personnage a encore sur lui.
    cash: i64,
    weapon: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Sub {
    Health, Look, Movement, Police, Weapons, World, Time, Weather, Travel, MyCar, Me,
    Behave, Doors, Engine, Condition, Driving, Physics, Move, Tools, Explosions,
    Shots, Loadouts, Category(&'static str), Cars, CarCategory(&'static str),
}

#[derive(Clone, Copy)]
enum Act {
    Delete, Bring, GoTo, Freeze(bool), Visible(bool), God(bool), Launch, Explode, Note,
    Kill, Heal, HandsUp, Wander, Calm, Follow, Attack, Search, TakeCash, TakeWeapon, TakeAll, KillEngine, ReviveEngine, OpenSettings, GetOut, Empty, Revive, Seat,
    Drive, Ride, Leave, Repair, Boost, Lock(bool), Door(u64, bool), AllDoors(bool), Pick,
    /// Fonction du jeu appliquee a la cible, avec ces arguments.
    Call(u64, &'static [Arg]),
    /// Options du menu principal.
    Menu(Action), Toggle(Switch), Set(Setting, usize),
    /// Deplacement par rapport au regard du joueur : avant, droite, haut (metres).
    Shift(f32, f32, f32), Turn(f32), Push(f32), Opacity(u64), Boom(f32),
    TeleportHere,
    Mark(Tag), Untag, Drink, Swing(f32), Ghost(bool),
    Open(Sub),
    Give(u32), SaveLoadout(usize), LoadLoadout(usize), Effect(Effect),
    Spawn(u64),
    /// Titre de section : ne se selectionne pas.
    Section,
}

/// Ce que l'utilisateur a dit d'un modele d'objet (le jeu ne donne pas les noms).
#[derive(Clone, Copy, PartialEq)]
enum Tag {
    Door,
    Vending,
}

/// Endroit du vehicule vise : (nom, numero de porte du jeu).
const PARTS: [(&str, u64); 6] = [("Porte avant gauche", 0), ("Porte avant droite", 1),
    ("Porte arriere gauche", 2), ("Porte arriere droite", 3), ("Capot", 4), ("Coffre", 5)];

type Entries = Vec<(&'static str, Act)>;

/// Les actions propres a ce qui est vise, puis les sous-menus.
fn actions(target: &Target, in_car: bool) -> Entries {
    use Act::*;
    let open = |s| Open(s);
    let mut thefts: Entries = Vec::new();
    if target.cash > 0 {
        thefts.push(("Voler son argent", TakeCash));
    }
    if target.weapon != 0 {
        thefts.push(("Voler son arme", TakeWeapon));
    }
    if thefts.len() > 1 {
        thefts.push(("Tout voler", TakeAll));
    }
    let mut list: Entries = match target.kind {
        Kind::Me => {
            let mut list = vec![("Me soigner", Menu(Action::Heal)), ("God mode", Toggle(Switch::God)),
                ("Sante  >", open(Sub::Health)), ("Apparence  >", open(Sub::Look)),
                ("Mouvement  >", open(Sub::Movement)), ("Police  >", open(Sub::Police)),
                ("Armes  >", open(Sub::Weapons)), ("Teleportation  >", open(Sub::Travel)),
                ("Monde  >", open(Sub::World)), ("Heure  >", open(Sub::Time)),
                ("Meteo  >", open(Sub::Weather)), ("Options (F2)", OpenSettings)];
            if in_car {
                list.push(("Ma voiture  >", open(Sub::MyCar)));
            }
            list.push(("Noter ces infos", Note));
            return list;
        }
        Kind::Ped if target.dead => {
            let mut list = vec![("Reanimer", Revive), ("Fouiller le corps", Search)];
            list.extend(thefts);
            if target.seated {
                list.push(("Sortir le corps", GetOut));
            }
            list
        }
        Kind::Ped => {
            let mut list = vec![("Fouiller", Search)];
            list.extend(thefts);
            if target.seated {
                list.push(("Le faire descendre", GetOut));
            }
            list.extend([("Comportement  >", open(Sub::Behave)), ("Sante  >", open(Sub::Health)),
                ("Apparence  >", open(Sub::Look))]);
            list
        }
        Kind::Vehicle => {
            let door = PARTS[target.part].1;
            let (show, hide) = match door {
                4 => ("Ouvrir le capot", "Fermer le capot"),
                5 => ("Ouvrir le coffre", "Fermer le coffre"),
                _ => ("Ouvrir cette porte", "Fermer cette porte"),
            };
            let mut list = vec![(PARTS[target.part].0, Section), (show, Door(door, true)), (hide, Door(door, false))];
            if door < 4 && !target.mine {
                list.push(("Crocheter la serrure", Pick));
            }
            list.push(("Tout le vehicule", Section));
            if target.mine {
                list.extend([("Sortir du vehicule", Leave), ("Moi  >", open(Sub::Me))]);
            } else {
                list.extend([("Monter au volant", Drive), ("Monter en passager", Ride)]);
            }
            list.push(("Faire sortir les occupants", Empty));
            list.push(if crate::engine::killed(target.entity) {
                ("Relancer le moteur", ReviveEngine)
            } else {
                ("Tuer le moteur", KillEngine)
            });
            list.extend([("Portes  >", open(Sub::Doors)), ("Moteur et phares  >", open(Sub::Engine)),
                ("Etat  >", open(Sub::Condition)), ("Conduite  >", open(Sub::Driving))]);
            list
        }
        Kind::Object => match target.tag {
            Some(Tag::Door) => vec![("Ouvrir la porte", Swing(std::f32::consts::FRAC_PI_2)),
                ("Fermer la porte", Swing(-std::f32::consts::FRAC_PI_2)),
                ("Passer a travers", Ghost(true)), ("Rendre solide", Ghost(false)),
                ("Ce n'est pas une porte", Untag)],
            Some(Tag::Vending) => vec![("Prendre une boisson", Drink), ("Ce n'est pas un distributeur", Untag)],
            None => vec![("C'est une porte", Mark(Tag::Door)), ("C'est un distributeur", Mark(Tag::Vending))],
        },
        Kind::World => {
            return vec![("Me teleporter ici", TeleportHere), ("Voitures  >", open(Sub::Cars)),
                ("Explosions  >", open(Sub::Explosions)), ("Teleportation  >", open(Sub::Travel)),
                ("Monde  >", open(Sub::World)), ("Heure  >", open(Sub::Time)),
                ("Meteo  >", open(Sub::Weather)), ("Options (F2)", OpenSettings), ("Noter ces infos", Note)];
        }
    };
    list.extend([("Deplacer  >", open(Sub::Move)), ("Physique  >", open(Sub::Physics)),
        ("Outils  >", open(Sub::Tools)), ("Noter ces infos", Note)]);
    list
}

/// Shot effects, loadouts, then one submenu per category of weapons.
fn weapons_menu() -> Entries {
    use Act::*;
    let mut list: Entries = vec![("Effets de tir  >", Open(Sub::Shots)), ("Mon equipement  >", Open(Sub::Loadouts))];
    let mut group = "";
    for weapon in crate::weapons::list() {
        if weapon.group != group {
            group = weapon.group;
            list.push((group, Open(Sub::Category(group))));
        }
    }
    list
}

fn shots_menu() -> Entries {
    use Act::*;
    use self::Effect as E;
    vec![("Aimbot", Effect(E::Aimbot)), ("Tir rapide", Effect(E::Rapid)),
        ("Chargeur infini", Toggle(Switch::InfiniteAmmo)), ("Degats x2", Effect(E::Damage2)),
        ("Degats x5", Effect(E::Damage5)), ("Degats x10", Effect(E::Damage10)),
        ("Un tir = un mort", Effect(E::Kill)), ("Munitions explosives", Effect(E::Explosive)),
        ("Grosses explosions", Effect(E::BigExplosive)), ("Tirer des voitures", Effect(E::Cars))]
}

fn loadouts_menu() -> Entries {
    use Act::*;
    vec![("Enregistrer equipement 1", SaveLoadout(0)), ("Reprendre equipement 1", LoadLoadout(0)),
        ("Enregistrer equipement 2", SaveLoadout(1)), ("Reprendre equipement 2", LoadLoadout(1)),
        ("Enregistrer equipement 3", SaveLoadout(2)), ("Reprendre equipement 3", LoadLoadout(2))]
}

/// (category, name, model) of every vehicle.
fn cars() -> &'static [(&'static str, String, u64)] {
    static CARS: std::sync::OnceLock<Vec<(&str, String, u64)>> = std::sync::OnceLock::new();
    CARS.get_or_init(crate::data::vehicles)
}

/// One submenu per category of vehicles.
fn cars_menu() -> Entries {
    let mut list: Entries = Vec::new();
    for (category, ..) in cars() {
        if !list.iter().any(|line| line.0 == *category) {
            list.push((category, Act::Open(Sub::CarCategory(category))));
        }
    }
    list
}

/// Contenu d'un sous-menu.
fn submenu(sub: Sub, target: &Target) -> Entries {
    use Act::*;
    use Switch as S;
    let me = target.kind == Kind::Me;
    let weather = |name| Menu(Action::Weather(crate::data::joaat(name)));
    match sub {
        Sub::Health if me => vec![("Me soigner", Menu(Action::Heal)), ("Nettoyer le sang", Menu(Action::Clean)),
            ("God mode", Toggle(S::God)), ("Ne tombe jamais", Toggle(S::NoRagdoll))],
        Sub::Health => vec![("Soigner", Heal), ("Tuer", Kill), ("Indestructible", God(true)),
            ("Destructible", God(false))],
        Sub::Look if me => vec![("Invisible", Toggle(S::Invisible)), ("Opacite 20 %", Set(Setting::Opacity, 0)),
            ("Opacite 40 %", Set(Setting::Opacity, 1)), ("Opacite 70 %", Set(Setting::Opacity, 2)),
            ("Opacite 100 %", Set(Setting::Opacity, 3)), ("Nettoyer le sang", Menu(Action::Clean))],
        Sub::Look => vec![("Invisible", Visible(false)), ("Visible", Visible(true)),
            ("Transparent", Opacity(100)), ("Opaque", Opacity(255))],
        Sub::Movement => vec![("Noclip (voler)", Toggle(S::Noclip)), ("Course rapide", Toggle(S::FastRun)),
            ("Figer", Toggle(S::Frozen)), ("Avancer de 5 m", Set(Setting::Jump, 0)),
            ("Avancer de 15 m", Set(Setting::Jump, 1)), ("Avancer de 50 m", Set(Setting::Jump, 2)),
            ("Avancer de 200 m", Set(Setting::Jump, 3)), ("Monter de 10 m", Shift(0.0, 0.0, 10.0)),
            ("Monter de 100 m", Shift(0.0, 0.0, 100.0)), ("Revenir en arriere", Menu(Action::Back))],
        Sub::Police => vec![("Jamais recherche", Toggle(S::NeverWanted)),
            ("Effacer les etoiles", Menu(Action::ClearWanted)), ("1 etoile", Set(Setting::Stars, 0)),
            ("3 etoiles", Set(Setting::Stars, 2)), ("5 etoiles", Set(Setting::Stars, 4)),
            ("Police aveugle", Toggle(S::PoliceBlind)), ("Pas de policiers", Toggle(S::NoCops)),
            ("Personne ne me voit", Toggle(S::Ignored))],
        Sub::Weapons => weapons_menu(),
        Sub::Shots => shots_menu(),
        Sub::Loadouts => loadouts_menu(),
        Sub::Cars => cars_menu(),
        Sub::CarCategory(category) => cars().iter().filter(|c| c.0 == category)
            .map(|c| (c.1.as_str(), Spawn(c.2))).collect(),
        Sub::Category(group) => crate::weapons::list().iter().filter(|w| w.group == group)
            .map(|w| (w.name, Give(w.hash))).collect(),
        Sub::World => vec![("Aucune circulation", Toggle(S::NoTraffic)), ("Rues desertes", Toggle(S::NoPeds)),
            ("Panique generale", Toggle(S::Panic)), ("Vitesse 0.25x", Set(Setting::GameSpeed, 1)),
            ("Vitesse 0.5x", Set(Setting::GameSpeed, 2)), ("Vitesse normale", Set(Setting::GameSpeed, 4)),
            ("Gravite normale", Set(Setting::Gravity, 0)), ("Gravite faible", Set(Setting::Gravity, 1)),
            ("Sans gravite", Set(Setting::Gravity, 3)), ("Vent fort", Set(Setting::Wind, 3)),
            ("Vent calme", Set(Setting::Wind, 0))],
        Sub::Time => vec![("Aube (6 h)", Set(Setting::Hour, 6)), ("Matin (9 h)", Set(Setting::Hour, 9)),
            ("Midi", Set(Setting::Hour, 12)), ("Apres-midi (16 h)", Set(Setting::Hour, 16)),
            ("Coucher de soleil (19 h)", Set(Setting::Hour, 19)), ("Nuit (23 h)", Set(Setting::Hour, 23)),
            ("Figer l'heure", Toggle(S::FrozenClock))],
        Sub::Weather => vec![("Meteo du jeu", Menu(Action::WeatherAuto)), ("Ciel degage", weather("am_clear")),
            ("Nuageux", weather("am_clouds")), ("Couvert", weather("am_overcast")),
            ("Brouillard", weather("am_fog")), ("Pluie", weather("am_rain")),
            ("Orage", weather("am_thunder_storm")), ("Ouragan", weather("am_hurricane"))],
        Sub::Travel => vec![("Aller au marqueur", Menu(Action::Waypoint)),
            ("Revenir en arriere", Menu(Action::Back)), ("Enregistrer position 1", Menu(Action::Save(0))),
            ("Enregistrer position 2", Menu(Action::Save(1))), ("Enregistrer position 3", Menu(Action::Save(2))),
            ("Aller position 1", Menu(Action::Load(0))), ("Aller position 2", Menu(Action::Load(1))),
            ("Aller position 3", Menu(Action::Load(2)))],
        Sub::MyCar => vec![("Reparer", Menu(Action::Repair)), ("Turbo", Set(Setting::Boost, 2)),
            ("Arret net", Menu(Action::Stop)), ("Remettre droit", Menu(Action::Flip)),
            ("Laver", Menu(Action::Wash)), ("Indestructible", Toggle(S::ToughVehicle)),
            ("Reparation auto", Toggle(S::AutoRepair)), ("Pneus increvables", Toggle(S::ToughTyres)),
            ("Colle a la moto", Toggle(S::StuckOnBike)), ("Sans gravite", Toggle(S::NoCarGravity))],
        Sub::Me => vec![("Me soigner", Menu(Action::Heal)), ("God mode", Toggle(S::God)),
            ("Invisible", Toggle(S::Invisible)), ("Effacer les etoiles", Menu(Action::ClearWanted)),
            ("Jamais recherche", Toggle(S::NeverWanted)), ("Chargeur infini", Toggle(S::InfiniteAmmo)),
            ("Aller au marqueur", Menu(Action::Waypoint))],
        Sub::Behave => vec![("Mains en l'air", HandsUp), ("Me suivre", Follow), ("Se promener", Wander),
            ("M'attaquer", Attack), ("Arreter ses actions", Calm), ("Monter avec moi", Seat),
            ("Le faire descendre", GetOut)],
        Sub::Doors => vec![("Porte avant gauche", Door(0, true)), ("Porte avant droite", Door(1, true)),
            ("Porte arriere gauche", Door(2, true)), ("Porte arriere droite", Door(3, true)),
            ("Capot", Door(4, true)), ("Coffre", Door(5, true)), ("Ouvrir tout", AllDoors(true)),
            ("Fermer tout", AllDoors(false)), ("Verrouiller", Lock(true)), ("Deverrouiller", Lock(false))],
        Sub::Engine => vec![
            ("Demarrer le moteur", Call(SET_VEHICLE_ENGINE_ON, &[I(1), I(1), I(0)])),
            ("Couper le moteur", Call(SET_VEHICLE_ENGINE_ON, &[I(0), I(1), I(0)])),
            ("Phares allumes", Call(SET_VEHICLE_LIGHTS, &[I(2)])),
            ("Phares eteints", Call(SET_VEHICLE_LIGHTS, &[I(1)])),
            ("Phares automatiques", Call(SET_VEHICLE_LIGHTS, &[I(0)])),
            ("Declencher l'alarme", Call(SET_VEHICLE_ALARM, &[I(1)])),
        ],
        Sub::Condition => vec![("Reparer", Repair),
            ("Laver", Call(SET_VEHICLE_DIRT_LEVEL, &[F(0.0)])),
            ("Salir", Call(SET_VEHICLE_DIRT_LEVEL, &[F(15.0)])),
            ("Indestructible", God(true)), ("Destructible", God(false)),
            ("Pneus increvables", Call(SET_VEHICLE_TYRES_CAN_BURST, &[I(0)])),
            ("Pneus normaux", Call(SET_VEHICLE_TYRES_CAN_BURST, &[I(1)])),
        ],
        Sub::Driving => vec![("Turbo", Boost),
            ("Propulser a 200", Call(SET_VEHICLE_FORWARD_SPEED, &[F(200.0), I(0)])),
            ("Marche arriere", Call(SET_VEHICLE_FORWARD_SPEED, &[F(-30.0), I(0)])),
            ("Arret net", Call(SET_VEHICLE_FORWARD_SPEED, &[F(0.0), I(0)])),
            ("Remettre droit", Call(SET_VEHICLE_ON_GROUND_PROPERLY, &[I(0), I(0), I(0)])),
            ("Sans gravite", Call(SET_VEHICLE_GRAVITY, &[I(0)])),
            ("Gravite normale", Call(SET_VEHICLE_GRAVITY, &[I(1)])),
        ],
        Sub::Physics => vec![("Figer", Freeze(true)), ("Defiger", Freeze(false)), ("Lancer en l'air", Launch),
            ("Pousser devant", Push(20.0)), ("Attirer vers moi", Push(-20.0)),
            ("Passer a travers", Ghost(true)), ("Rendre solide", Ghost(false))],
        Sub::Move => vec![("Amener devant moi", Bring), ("Me teleporter dessus", GoTo),
            ("Eloigner de 1 m", Shift(1.0, 0.0, 0.0)), ("Rapprocher de 1 m", Shift(-1.0, 0.0, 0.0)),
            ("Vers la droite", Shift(0.0, 1.0, 0.0)), ("Vers la gauche", Shift(0.0, -1.0, 0.0)),
            ("Monter de 1 m", Shift(0.0, 0.0, 1.0)), ("Descendre de 1 m", Shift(0.0, 0.0, -1.0)),
            ("Tourner a gauche", Turn(std::f32::consts::FRAC_PI_4)),
            ("Tourner a droite", Turn(-std::f32::consts::FRAC_PI_4))],
        Sub::Tools => vec![("Exploser", Explode), ("Invisible", Visible(false)), ("Visible", Visible(true)),
            ("Indestructible", God(true)), ("Destructible", God(false)), ("Supprimer", Delete)],
        Sub::Explosions => vec![("Petite", Boom(1.0)), ("Moyenne", Boom(5.0)), ("Enorme", Boom(20.0))],
    }
}

/// Where the camera looks.
pub(crate) struct Aim {
    pub at: [f32; 3],
    pub entity: Entity,
    pub direction: [f32; 3],
    /// False when nothing was in range.
    pub hit: bool,
}

pub(crate) unsafe fn aim(api: &Api, range: f32) -> Option<Aim> {
    let (from, pitch, yaw) = camera(api);
    let direction = [-yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()];
    let to = [0, 1, 2].map(|i| from[i] + direction[i] * range);
    let (mut at, mut entity) = ray(api, from, to, ped(api))?;
    if let Some(car) = vehicle(api).filter(|&c| c == entity) {
        (at, entity) = ray(api, from, to, car)?;
    }
    let travelled = [0, 1, 2].map(|i| (at[i] - from[i]).powi(2)).iter().sum::<f32>().sqrt();
    Some(Aim { at, entity, direction, hit: travelled > 0.5 && travelled < range - 1.0 })
}

/// Quelle partie du vehicule est sous le curseur.
unsafe fn part(api: &Api, car: Entity, at: [f32; 3]) -> usize {
    let origin = position(api, car);
    let forward = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(car)]));
    let (dx, dy) = (at[0] - origin[0], at[1] - origin[1]);
    let ahead = dx * forward[0] + dy * forward[1];
    let side = dx * forward[1] - dy * forward[0];
    if ahead > 1.4 {
        4
    } else if ahead < -1.4 {
        5
    } else {
        (ahead < 0.0) as usize * 2 + (side > 0.0) as usize
    }
}

fn tags_file() -> std::path::PathBuf {
    crate::log::folder().join("objets.txt")
}

fn load_tags() -> Vec<(u64, Tag)> {
    std::fs::read_to_string(tags_file()).unwrap_or_default().lines()
        .filter_map(|line| {
            let (model, tag) = line.split_once(' ')?;
            Some((model.parse().ok()?, if tag == "porte" { Tag::Door } else { Tag::Vending }))
        })
        .collect()
}

fn save_tags(tags: &[(u64, Tag)]) {
    let text: String = tags.iter()
        .map(|(model, tag)| format!("{model} {}\n", if *tag == Tag::Door { "porte" } else { "distributeur" }))
        .collect();
    if let Err(e) = std::fs::write(tags_file(), text) {
        crate::log::write(&format!("objets non enregistres : {e}"));
    }
}

#[derive(Default)]
pub struct Context {
    active: bool,
    /// Cible choisie et coin haut gauche de son menu.
    chosen: Option<(Target, f32, f32)>,
    sub: Option<Sub>,
    /// Submenu of the submenu (a category of weapons).
    deeper: Option<Sub>,
    /// Buttons scrolled past in the menu, the submenu and the one after.
    scroll: [usize; 3],
    /// Scroll bar being dragged.
    drag: Option<usize>,
    tags: Option<Vec<(u64, Tag)>>,
    /// Noms connus des modeles (vehicules et personnages).
    names: Option<Vec<(u64, String)>>,
    /// The selected entity, made see-through, and its opacity before that.
    dimmed: Option<(Entity, u64)>,
    /// Personnage en cours de reanimation.
    reviving: Option<(Entity, Instant)>,
    /// Vehicule dont on attend que le volant se libere.
    boarding: Option<(Entity, Instant)>,
}

const ROW: f32 = 0.028;
const WIDTH: f32 = 0.18;
const HEAD: f32 = 0.032;
const INFO: f32 = 0.021;
/// Width of the scroll bar column.
const BAR: f32 = 0.012;

#[repr(C, align(16))]
#[derive(Default)]
pub(crate) struct Out(pub [u64; 2]);

unsafe fn flag(api: &Api, id: u64, e: Entity) -> bool {
    api.call(id, &[E(e)])[0] & 0xFF != 0
}

/// Un rayon : (point touche, entite ou zero).
unsafe fn ray(api: &Api, from: [f32; 3], to: [f32; 3], ignore: Entity) -> Option<([f32; 3], Entity)> {
    // Dernier argument 4 : garde les vitres, grillages et feuillages.
    let handle = api.call(START_PROBE, &[pack(from), pack(to), I(-1i64 as u64), E(ignore), I(4)])[0];
    let (mut hit, mut end, mut normal, mut entity) = (Out::default(), Out::default(), Out::default(), Out::default());
    let pointer = |o: &mut Out| I(o.0.as_mut_ptr() as u64);
    let args = [I(handle & 0xFFFF_FFFF), pointer(&mut hit), pointer(&mut end), pointer(&mut normal),
        pointer(&mut entity), I(0)];
    let status = api.call(GET_PROBE_RESULT, &args)[0] & 0xFFFF_FFFF;
    if status != 2 || std::ptr::read_volatile(&hit.0[0]) & 0xFF == 0 {
        return None;
    }
    let mut entity = std::ptr::read_volatile(&entity.0);
    if entity != [0; 2] && !flag(api, DOES_ENTITY_EXIST, entity) {
        entity = [0; 2];
    }
    Some((unpack(std::ptr::read_volatile(&end.0)), entity))
}

/// Ce qui est sous le point (x, y) de l'ecran, y compris la voiture du joueur.
unsafe fn probe(api: &Api, x: f32, y: f32, aspect: f32, range: f32, choose_self: bool) -> Option<Target> {
    let (camera, pitch, yaw) = camera(api);
    let mut fov = f32::from_bits(api.call(GET_CAM_FOV, &[])[0] as u32);
    if !(fov > 1.0 && fov < 170.0) {
        fov = 50.0;
    }
    let forward = [-yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()];
    let right = [yaw.cos(), yaw.sin(), 0.0];
    let up = [right[1] * forward[2], -right[0] * forward[2], right[0] * forward[1] - right[1] * forward[0]];
    let half = (fov.to_radians() * 0.5).tan();
    let (nx, ny) = ((x - 0.5) * 2.0 * half * aspect, (0.5 - y) * 2.0 * half);
    let mut dir = [0.0; 3];
    for i in 0..3 {
        dir[i] = forward[i] + right[i] * nx + up[i] * ny;
    }
    let length = dir.iter().map(|v| v * v).sum::<f32>().sqrt();
    let to = [0, 1, 2].map(|i| camera[i] + dir[i] / length * range);

    let me = ped(api);
    let car = vehicle(api);
    let (mut at, mut entity) = ray(api, camera, to, [0; 2])?;
    // Se viser soi-meme est permis, sauf de tout pres (vue interieure) ou si l option est coupee.
    let near = [0, 1, 2].map(|i| (at[i] - camera[i]).powi(2)).iter().sum::<f32>() < 0.6;
    if entity == me && (near || !choose_self) {
        // Le rayon a touche le joueur : on regarde derriere, sinon c'est sa voiture.
        match ray(api, camera, to, me) {
            Some(behind) if behind.1 != [0; 2] => (at, entity) = behind,
            other => match car {
                Some(car) => entity = car,
                None => (at, entity) = other?,
            },
        }
    }
    // Vue interieure : on vise a travers ses propres vitres.
    if let Some(car) = car.filter(|&c| c == entity) {
        let origin = position(api, car);
        if [0, 1, 2].map(|i| (origin[i] - camera[i]).powi(2)).iter().sum::<f32>() < 2.5 {
            if let Some(behind) = ray(api, camera, to, car).filter(|b| b.1 != [0; 2] && b.1 != me) {
                (at, entity) = behind;
            }
        }
    }

    let kind = if entity == me {
        Kind::Me
    } else if entity == [0; 2] {
        Kind::World
    } else if flag(api, IS_ENTITY_A_PED, entity) {
        Kind::Ped
    } else if flag(api, IS_ENTITY_A_VEHICLE, entity) {
        Kind::Vehicle
    } else {
        Kind::Object
    };
    let distance = [0, 1, 2].map(|i| (at[i] - camera[i]).powi(2)).iter().sum::<f32>().sqrt();
    let mut target = Target { kind, entity, at, distance, part: 0, dead: false, seated: false,
        mine: car == Some(entity), model: 0, tag: None, cash: 0, weapon: 0 };
    match kind {
        Kind::Ped => {
            target.dead = api.call(IS_PED_DEAD_OR_DYING, &[E(entity), I(1)])[0] & 0xFF != 0;
            target.seated = api.call(IS_PED_IN_ANY_VEHICLE, &[E(entity), I(0), I(0), I(0)])[0] & 0xFF != 0;
            (target.cash, target.weapon) = crate::rob::loot(api, entity);
        }
        Kind::Vehicle => target.part = part(api, entity, at),
        _ => {}
    }
    if kind != Kind::World {
        target.model = api.call(GET_ENTITY_MODEL, &[E(entity)])[0];
    }
    Some(target)
}

/// Comme `probe`, mais accroche un objet tout proche du curseur (poteaux, petits props).
unsafe fn pick(api: &Api, x: f32, y: f32, aspect: f32, range: f32, me: bool) -> Option<Target> {
    let center = probe(api, x, y, aspect, range, me);
    if center.is_some_and(|t| t.kind != Kind::World) {
        return center;
    }
    const R: f32 = 0.009;
    for (dx, dy) in [(R, 0.0), (-R, 0.0), (0.0, R), (0.0, -R), (R, R), (-R, -R), (R, -R), (-R, R)] {
        let near = probe(api, x + dx / aspect, y + dy, aspect, range, me);
        if near.is_some_and(|t| t.kind != Kind::World) {
            return near;
        }
    }
    center
}

fn allowed(t: &Trainer, kind: Kind) -> bool {
    t.is(match kind {
        Kind::Me => Switch::CtxSelf,
        Kind::Ped => Switch::CtxPeds,
        Kind::Vehicle => Switch::CtxVehicles,
        Kind::Object => Switch::CtxObjects,
        Kind::World => Switch::CtxWorld,
    })
}

fn title(target: &Target) -> String {
    let kind = match target.kind {
        Kind::Me => "Moi",
        Kind::Ped if target.dead => "Corps",
        Kind::Ped => "Personnage",
        Kind::Vehicle if target.mine => "Ma voiture",
        Kind::Vehicle => PARTS[target.part].0,
        Kind::Object if target.tag == Some(Tag::Door) => "Porte",
        Kind::Object if target.tag == Some(Tag::Vending) => "Distributeur",
        Kind::Object => "Objet",
        Kind::World => "Sol / decor",
    };
    format!("{}  {:.0} m", crate::lang::tr(kind), target.distance)
}

/// Lignes d'information affichees au-dessus des actions.
unsafe fn details(api: &Api, target: &Target, names: &[(u64, String)]) -> Vec<String> {
    let mut lines = Vec::new();
    let at = if target.kind == Kind::World { target.at } else { position(api, target.entity) };
    if target.kind != Kind::World {
        if let Some((_, name)) = names.iter().find(|n| n.0 == target.model) {
            lines.push(name.clone());
        }
        lines.push(format!("{} 0x{:016X}", crate::lang::tr("Modele"), target.model));
    }
    match target.kind {
        Kind::Me | Kind::Ped => crate::info::ped(api, target.entity, &mut lines),
        Kind::Vehicle => crate::info::vehicle(api, target.entity, target.model, &mut lines),
        Kind::Object => crate::info::object(api, target.entity, &mut lines),
        Kind::World => {}
    }
    if target.cash > 0 {
        lines.push(format!("{} {} $", crate::lang::tr("Argent"), target.cash));
    }
    if target.weapon != 0 {
        lines.push(crate::lang::tr("Arme").to_string());
    }
    lines.push(format!("X {:.2}   Y {:.2}", at[0], at[1]));
    let mut last = format!("Z {:.2}", at[2]);
    if target.kind != Kind::World {
        let heading = f32::from_bits(api.call(GET_ENTITY_HEADING, &[E(target.entity)])[0] as u32);
        last += &format!("   {} {:.0} deg", crate::lang::tr("Cap"), heading.to_degrees().rem_euclid(360.0));
    }
    lines.push(last);
    lines
}

unsafe fn delete(api: &Api, target: &Target) {
    let e = target.entity;
    api.call(SET_ENTITY_AS_MISSION_ENTITY, &[E(e), I(1), I(1)]);
    let id = match target.kind {
        Kind::Ped => DELETE_PED,
        Kind::Vehicle => DELETE_VEHICLE,
        _ => DELETE_ENTITY,
    };
    // Ces fonctions prennent l'adresse de la reference et l'effacent.
    let mut reference = Out(e);
    api.call(id, &[I(reference.0.as_mut_ptr() as u64)]);
}

/// Sort quelqu un d un vehicule. Un mort ne peut pas descendre seul : on le deplace a cote.
unsafe fn eject(api: &Api, who: Entity, car: Entity) {
    if api.call(IS_PED_DEAD_OR_DYING, &[E(who), I(1)])[0] & 0xFF == 0 {
        // 16 : sortie immediate.
        api.call(TASK_LEAVE_VEHICLE, &[E(who), E(car), I(16), E([0; 2]), I(0), I(0)]);
        return;
    }
    let origin = position(api, car);
    let forward = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(car)]));
    api.call(CLEAR_PED_TASKS, &[E(who), I(1), I(1)]);
    place(api, who, [origin[0] - forward[1] * 2.2, origin[1] + forward[0] * 2.2, origin[2] + 0.3]);
}

unsafe fn restore_health(api: &Api, who: Entity) {
    let max = api.call(GET_ENTITY_MAX_HEALTH, &[E(who), I(0)])[0] & 0xFFFF_FFFF;
    if max > 0 {
        api.call(SET_ENTITY_HEALTH, &[E(who), I(max), E([0; 2]), I(0), I(0)]);
    }
}

unsafe fn perform(api: &Api, t: &mut Trainer, act: Act, target: &Target) {
    let me = ped(api);
    let e = target.entity;
    match act {
        Act::Delete => delete(api, target),
        Act::Spawn(model) => t.spawn_at(api, model, [target.at[0], target.at[1], target.at[2] + 0.5], false),
        Act::Give(weapon) => crate::weapons::give(weapon),
        Act::SaveLoadout(slot) => crate::weapons::save_loadout(api, t, slot),
        Act::LoadLoadout(slot) => crate::weapons::load_loadout(t, slot),
        Act::Effect(effect) => crate::weapons::toggle(effect),
        Act::OpenSettings => t.open_settings = true,
        Act::KillEngine => {
            crate::engine::kill(api, e);
            t.say("Moteur tue");
        }
        Act::ReviveEngine => crate::engine::restore(api, e),
        Act::TakeCash => crate::rob::take_cash(api, t, e),
        Act::TakeWeapon => crate::rob::take_weapon(api, t, e),
        Act::TakeAll => {
            crate::rob::take_cash(api, t, e);
            crate::rob::take_weapon(api, t, e);
        }
        Act::Search => {
            let money = crate::rob::cash(api, e);
            crate::log::write(&format!("search: cash {money} $, weapon {:08X}", crate::rob::weapon(api, e)));
            let armed = if crate::rob::weapon(api, e) != 0 { "arme" } else { "pas d'arme" };
            t.say(format!("{money} $  -  {}", crate::lang::tr(armed)));
        }
        Act::GetOut => {
            let car = api.call(GET_VEHICLE_PED_IS_USING, &[E(e), I(0)]);
            eject(api, e, car);
        }
        Act::Empty => {
            let mut count = 0;
            for seat in -1i64..4 {
                let occupant = api.call(GET_PED_IN_VEHICLE_SEAT, &[E(e), I(seat as u64)]);
                if occupant != [0; 2] && occupant != me {
                    eject(api, occupant, e);
                    count += 1;
                }
            }
            if count == 0 {
                t.say("Personne a faire sortir");
            }
        }
        Act::Leave => {
            api.call(TASK_LEAVE_VEHICLE, &[E(me), E(e), I(0), E([0; 2]), I(0), I(0)]);
        }
        Act::Door(door, true) => {
            api.call(SET_VEHICLE_DOOR_OPEN, &[E(e), I(door), I(0), I(0)]);
        }
        Act::Door(door, false) => {
            api.call(SET_VEHICLE_DOOR_SHUT, &[E(e), I(door), I(0)]);
        }
        Act::AllDoors(true) => {
            for door in 0..6 {
                api.call(SET_VEHICLE_DOOR_OPEN, &[E(e), I(door), I(0), I(0)]);
            }
        }
        Act::AllDoors(false) => {
            api.call(SET_VEHICLE_DOORS_SHUT, &[E(e), I(0)]);
        }
        Act::Call(id, rest) => {
            let mut args = vec![E(e)];
            args.extend_from_slice(rest);
            api.call(id, &args);
        }
        Act::Drink => {
            t.run(api, &Action::Heal);
            t.say("Tu bois une boisson : soigne");
        }
        Act::Swing(angle) => {
            let heading = f32::from_bits(api.call(GET_ENTITY_HEADING, &[E(e)])[0] as u32);
            api.call(SET_ENTITY_HEADING, &[E(e), F(heading + angle)]);
        }
        Act::Ghost(on) => {
            api.call(SET_ENTITY_COLLISION, &[E(e), I(!on as u64), I(1), I(0)]);
        }
        Act::Bring => {
            let at = position(api, me);
            let way = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(me)]));
            place(api, e, [at[0] + way[0] * 4.0, at[1] + way[1] * 4.0, at[2]]);
        }
        Act::GoTo => {
            let at = position(api, e);
            place(api, body(api), [at[0], at[1], at[2] + 1.5]);
        }
        Act::Freeze(on) => {
            api.call(FREEZE_ENTITY_POSITION, &[E(e), I(on as u64)]);
        }
        Act::Visible(on) => {
            api.call(SET_ENTITY_VISIBLE, &[E(e), I(on as u64)]);
        }
        Act::God(on) => {
            api.call(SET_ENTITY_INVINCIBLE, &[E(e), I(on as u64)]);
        }
        Act::Launch => {
            api.call(SET_ENTITY_VELOCITY, &[E(e), pack([0.0, 0.0, 25.0])]);
        }
        Act::Explode => {
            api.call(ADD_EXPLOSION, &[pack(target.at), I(2), F(3.0), I(1), I(0), F(1.0)]);
        }
        Act::Kill => {
            api.call(SET_ENTITY_HEALTH, &[E(e), I(0), E(me), I(0), I(0)]);
        }
        Act::Heal => {
            let max = api.call(GET_ENTITY_MAX_HEALTH, &[E(e), I(0)])[0] & 0xFFFF_FFFF;
            api.call(SET_ENTITY_HEALTH, &[E(e), I(max), E([0; 2]), I(0), I(0)]);
        }
        Act::HandsUp => {
            api.call(TASK_HANDS_UP, &[E(e), I(10000), E(me), I(-1i64 as u64), I(0)]);
        }
        Act::Wander => {
            api.call(TASK_WANDER, &[E(e), F(10.0), I(10)]);
        }
        Act::Calm => {
            api.call(CLEAR_PED_TASKS, &[E(e), I(1), I(1)]);
        }
        Act::Follow => {
            api.call(TASK_FOLLOW, &[E(e), E(me), pack([0.0, -1.5, 0.0]), F(2.0), I(-1i64 as u64), F(0.75),
                I(1), I(0), I(0), I(0), I(0)]);
        }
        Act::Attack => {
            api.call(TASK_COMBAT, &[E(e), E(me), I(0), I(0), I(0), I(0)]);
        }
        Act::Ride => {
            let free = (0..4).find(|&seat| api.call(IS_VEHICLE_SEAT_FREE, &[E(e), I(seat)])[0] & 0xFF != 0);
            match free {
                Some(seat) => {
                    api.call(SET_PED_INTO_VEHICLE, &[E(me), E(e), I(seat)]);
                }
                None => t.say("Aucune place passager libre"),
            }
        }
        Act::Repair => {
            api.call(SET_VEHICLE_FIXED, &[E(e)]);
        }
        Act::Boost => {
            let value = Setting::Boost.value(t.choice[Setting::Boost as usize]);
            api.call(SET_VEHICLE_FORWARD_SPEED, &[E(e), F(value), I(0)]);
        }
        Act::Lock(on) => {
            api.call(SET_VEHICLE_DOORS_LOCKED, &[E(e), I(if on { 2 } else { 1 })]);
        }
        Act::TeleportHere => {
            place(api, body(api), [target.at[0], target.at[1], target.at[2] + 1.0]);
        }
        Act::Menu(action) => t.run(api, &action),
        Act::Toggle(switch) => t.toggle(switch),
        Act::Set(setting, choice) => {
            t.choice[setting as usize] = choice;
            t.dirty = true;
            t.apply(api, setting);
        }
        Act::Seat => match vehicle(api) {
            Some(car) => {
                api.call(SET_PED_INTO_VEHICLE, &[E(e), E(car), I(0)]);
            }
            None => t.say("Monte d abord dans un vehicule"),
        },
        Act::Shift(ahead, side, up) => {
            let way = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(me)]));
            let target = if e == me { body(api) } else { e };
            let at = position(api, target);
            place(api, target, [at[0] + way[0] * ahead + way[1] * side,
                at[1] + way[1] * ahead - way[0] * side, at[2] + up]);
        }
        Act::Turn(angle) => {
            let heading = f32::from_bits(api.call(GET_ENTITY_HEADING, &[E(e)])[0] as u32);
            api.call(SET_ENTITY_HEADING, &[E(e), F(heading + angle)]);
        }
        Act::Push(speed) => {
            let way = unpack(api.call(GET_ENTITY_FORWARD_VECTOR, &[E(me)]));
            api.call(SET_ENTITY_VELOCITY, &[E(e), pack([way[0] * speed, way[1] * speed, 2.0])]);
        }
        Act::Opacity(alpha) => {
            api.call(SET_ENTITY_ALPHA, &[E(e), I(alpha), I(0)]);
        }
        Act::Boom(size) => {
            api.call(ADD_EXPLOSION, &[pack(target.at), I(2), F(size), I(1), I(0), F(1.0)]);
        }
        // Geres par le menu lui-meme.
        Act::Section | Act::Drive | Act::Revive | Act::Pick | Act::Mark(_) | Act::Untag | Act::Open(_) | Act::Note => {}
    }
}

unsafe fn distance_to(api: &Api, e: Entity) -> f32 {
    let (a, b) = (position(api, ped(api)), position(api, e));
    [0, 1, 2].map(|i| (a[i] - b[i]).powi(2)).iter().sum::<f32>().sqrt()
}

/// Hauteur d'une liste ; `head` est la place prise par le titre et les infos.
fn height(rows: usize, head: f32) -> f32 {
    rows as f32 * ROW + head + 0.008
}

fn view(list: &[(&str, Act)]) -> View {
    View::new(list.iter().map(|a| !matches!(a.1, Act::Section)))
}

/// What the mouse did since the last picture.
#[derive(Clone, Copy)]
struct Mouse {
    at: (f32, f32),
    /// Left or right button.
    click: bool,
    /// Left button: may grab a scroll bar.
    pressed: bool,
    notches: i32,
}

fn head(info: usize) -> f32 {
    HEAD + info as f32 * INFO + 0.008
}

fn within((x, y): (f32, f32), left: f32, top: f32, height: f32) -> bool {
    x >= left && x <= left + WIDTH && y >= top && y <= top + height
}

/// Left edges of the submenu and of the one after, for a menu at `left`. Both go the same way, so the mouse never
/// has to cross the menu to reach the third column: to the right if all three fit there, else to the left.
fn columns(left: f32) -> [f32; 2] {
    let step = if left + 3.0 * WIDTH + 0.002 < 0.995 { WIDTH + 0.001 } else { -WIDTH - 0.001 };
    [left + step, left + 2.0 * step]
}

/// Dessine une liste ; renvoie l'action sous le curseur. Le titre et les infos ne se selectionnent pas.
unsafe fn panel(api: &Api, t: &Trainer, header: Option<(&str, &[String])>, list: &[(&str, Act)],
                (offset, left, top): (usize, f32, f32), (x, y): (f32, f32), accent: u32) -> Option<Act> {
    let above = header.map_or(0.0, |h| head(h.1.len()));
    let view = view(list);
    let scrolls = view.max() > 0;
    // Room kept at the right for the scroll bar.
    let wide = if scrolls { WIDTH - BAR } else { WIDTH };
    api.rect(left, top, WIDTH, height(view.rows(), above), 0x0F1117F2);
    let mut first = top + 0.004;
    if let Some((title, info)) = header {
        api.rect(left, top, WIDTH, 0.003, accent);
        api.text(title, left + 0.008, top + 0.008, 0.018, accent, Align::Left);
        for (i, line) in info.iter().enumerate() {
            api.text(line, left + 0.008, top + HEAD + i as f32 * INFO, 0.0145, 0x9AA1AEFF, Align::Left);
        }
        api.rect(left + 0.008, top + above - 0.004, WIDTH - 0.016, 0.0015, 0x3A3F4BFF);
        first = top + above;
    }
    // One highlight per column.
    let bar = if header.is_some() { 2 } else { 4 + 2 * (left * 100.0) as usize };
    let mut hovered = None;
    if scrolls {
        let track = view.rows() as f32 * ROW;
        let (at, size) = view.thumb(offset);
        api.rect(left + WIDTH - 0.007, first, 0.003, track, 0x3A3F4BFF);
        api.rect(left + WIDTH - 0.0078, first + at * track, 0.0046, size * track, accent);
    }
    for (i, (label, act)) in list[view.range(offset)].iter().enumerate() {
        let row = first + i as f32 * ROW;
        if matches!(act, Act::Section) {
            if i > 0 {
            api.rect(left + 0.008, row + 0.004, WIDTH - 0.016, 0.0015, 0x3A3F4BFF);
            }
            api.text(label, left + 0.008, row + 0.009, 0.0145, accent, Align::Left);
            continue;
        }
        if x >= left && x < left + wide && y >= row && y < row + ROW {
            api.bar(bar, left, row, wide, ROW, 0xFFFFFF18);
            api.bar(bar + 1, left, row, 0.0022, ROW, accent);
            hovered = Some(*act);
        }
        // Les sous-menus ont une fleche dessinee a droite.
        let shown = crate::lang::tr(label).trim_end_matches('>').trim_end();
        api.text(shown, left + 0.01, row + 0.005, 0.018, 0xE8EAEDFF, Align::Left);
        if matches!(act, Act::Open(_)) {
            api.arrow(left + wide - 0.012, row + ROW / 2.0, 0.012, accent);
        }
        let marked = match act {
            Act::Toggle(s) => Some(t.on[*s as usize]),
            Act::Effect(e) => Some(crate::weapons::on(*e)),
            Act::Set(s @ (Setting::CtxKey | Setting::CtxSens | Setting::CtxRange | Setting::Language
                | Setting::Accent), i) => Some(t.choice[*s as usize] == *i),
            _ => None,
        };
        if let Some(active) = marked {
            let color = if active { accent } else { 0x3A3F4BFF };
            api.rect(left + wide - 0.018, row + 0.008, 0.008, 0.012, color);
        }
    }
    hovered
}

impl Context {
    /// Gives the dimmed entity its opacity back.
    pub unsafe fn release(&mut self, api: &Api) {
        let Some((entity, before)) = self.dimmed.take() else { return };
        if !flag(api, DOES_ENTITY_EXIST, entity) {
            return;
        }
        if (1..255).contains(&before) {
            api.call(SET_ENTITY_ALPHA, &[E(entity), I(before), I(0)]);
        } else {
            api.call(RESET_ENTITY_ALPHA, &[E(entity)]);
        }
    }

    /// What has its menu open is see-through, so it stands out. Not the ground.
    unsafe fn highlight(&mut self, api: &Api) {
        let wanted = self.chosen.filter(|c| c.0.kind != Kind::World).map(|c| c.0.entity);
        if self.dimmed.map(|d| d.0) == wanted {
            return;
        }
        self.release(api);
        if let Some(entity) = wanted.filter(|&e| flag(api, DOES_ENTITY_EXIST, e)) {
            let before = api.call(GET_ENTITY_ALPHA, &[E(entity)])[0] & 0xFFFF_FFFF;
            api.call(SET_ENTITY_ALPHA, &[E(entity), I(150), I(0)]);
            self.dimmed = Some((entity, before));
        }
    }

    /// Appele a chaque image.
    pub unsafe fn frame(&mut self, api: &Api, t: &mut Trainer) {
        self.board(api, t);
        self.check_revival(api, t);
        let held = keys::context_held();
        if held != self.active {
            self.active = held;
            self.chosen = None;
            if t.is(Switch::CtxSlowMo) {
                let speed = Setting::GameSpeed.value(t.choice[Setting::GameSpeed as usize]);
                api.call(SET_TIME_SCALE, &[F(if held { 0.1 } else { speed })]);
            }
        }
        self.highlight(api);
        let (left_click, right_click) = keys::clicks();
        let notches = keys::wheel();
        if !keys::left_held() {
            self.drag = None;
        }
        if !held {
            return;
        }
        if t.is(Switch::CtxSlowMo) {
            api.call(SET_TIME_SCALE, &[F(0.1)]);
        }
        let (x, y) = keys::cursor();
        let aspect = keys::aspect();
        let accent = ACCENTS[t.choice[Setting::Accent as usize]].1;
        if let Some((target, left, top)) = self.chosen {
            self.popup(api, t, target, left, top, Mouse { at: (x, y), click: left_click || right_click,
                pressed: left_click, notches }, accent);
        } else {
            let range = Setting::CtxRange.value(t.choice[Setting::CtxRange as usize]);
            let mut hover = pick(api, x, y, aspect, range, t.is(Switch::CtxSelf)).filter(|h| allowed(t, h.kind));
            if let Some(h) = hover.as_mut().filter(|h| h.kind == Kind::Object) {
                let tags = self.tags.get_or_insert_with(load_tags);
                h.tag = tags.iter().find(|k| k.0 == h.model).map(|k| k.1);
            }
            if let Some(h) = hover {
                if t.is(Switch::CtxInfo) {
                    api.rect(x + 0.014, y + 0.012, 0.12, 0.05, 0x0F1117E6);
                    api.text(&title(&h), x + 0.019, y + 0.017, 0.017, accent, Align::Left);
                    api.text("Clic droit : actions", x + 0.019, y + 0.039, 0.014, 0xE8EAEDFF, Align::Left);
                }
                if right_click {
                    self.sub = None;
                    self.scroll = [0; 3];
                    self.deeper = None;
                    self.drag = None;
                    self.chosen = Some((h, (x + 0.008).min(0.995 - WIDTH), y));
                }
            }
        }
        overlay::CURSOR_COLOR.store(accent, SeqCst);
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn popup(&mut self, api: &Api, t: &mut Trainer, target: Target, left: f32, top: f32,
                    mouse: Mouse, accent: u32) {
        let Mouse { at: cursor, click, pressed, notches } = mouse;
        if target.kind != Kind::World && !flag(api, DOES_ENTITY_EXIST, target.entity) {
            self.chosen = None;
            return;
        }
        let names = self.names.get_or_insert_with(|| {
            crate::data::vehicles().into_iter().chain(crate::data::peds())
                .map(|(_, name, key)| (key, name))
                .collect()
        });
        let info = details(api, &target, names);
        if target.kind == Kind::Me {
            crate::weapons::load(api);
        }
        let list = actions(&target, vehicle(api).is_some());
        let title = title(&target);
        let above = head(info.len());
        let main = view(&list);
        let size = height(main.rows(), above);
        let top = top.min(0.99 - size).max(0.01);
        // A submenu opens beside the line it comes from: (entries, view, x, y, height).
        let beside = |sub: Sub, parent: &Entries, offset: usize, top: f32, x: f32| {
            let shown = view(parent);
            let range = shown.range(offset);
            let row = parent.iter().position(|a| matches!(a.1, Act::Open(s) if s == sub))?;
            if !range.contains(&row) {
                return None;
            }
            let entries = submenu(sub, &target);
            let inner = view(&entries);
            let size = height(inner.rows(), 0.0);
            let y = (top + (row - range.start) as f32 * ROW).min(0.99 - size).max(0.01);
            Some((entries, inner, x, y, size))
        };
        let [first_x, second_x] = columns(left);
        let first = |me: &Self| me.sub.and_then(|s| beside(s, &list, me.scroll[0], top + above, first_x));
        let second = |me: &Self| {
            let (entries, _, _, y, _) = first(me)?;
            beside(me.deeper?, &entries, me.scroll[1], y, second_x)
        };
        // Long lists move faster under the wheel.
        let fast = |view: &View| if view.max() > 20 { 3 } else { 1 };
        let mut on_bar = false;
        let over_second = second(self).filter(|s| within(cursor, s.2, s.3, s.4));
        let over_first = first(self).filter(|s| within(cursor, s.2, s.3, s.4));
        if let Some((_, inner, x, y, _)) = &over_second {
            self.scroll[2] = inner.scroll(self.scroll[2], notches * fast(inner));
            on_bar = self.bar(2, inner, *x, *y + 0.004, cursor, pressed);
        } else if let Some((_, inner, x, y, _)) = &over_first {
            let before = self.scroll[1];
            self.scroll[1] = inner.scroll(before, notches * fast(inner));
            on_bar = self.bar(1, inner, *x, *y + 0.004, cursor, pressed);
            if self.scroll[1] != before {
                self.deeper = None; // its line has moved
            }
        } else {
            let before = self.scroll[0];
            self.scroll[0] = main.scroll(before, notches);
            on_bar |= self.bar(0, &main, left, top + above, cursor, pressed);
            if self.scroll[0] != before {
                self.sub = None;
            }
        }
        let mut picked = panel(api, t, Some((&title, &info)), &list, (self.scroll[0], left, top), cursor, accent);
        let mut inside = within(cursor, left, top, size);

        // Un sous-menu s'ouvre au survol, a cote, et se ferme sur une autre ligne.
        match picked {
            Some(Act::Open(sub)) => {
                if self.sub != Some(sub) {
                    self.scroll[1] = 0;
                    self.deeper = None;
                }
                self.sub = Some(sub);
            }
            Some(_) => self.sub = None,
            None => {}
        }
        if self.sub.is_none() {
            self.deeper = None;
        }
        if let Some((entries, _, x, y, size)) = first(self) {
            let under = panel(api, t, None, &entries, (self.scroll[1], x, y), cursor, accent);
            inside |= within(cursor, x, y, size);
            match under {
                Some(Act::Open(sub)) => {
                    if self.deeper != Some(sub) {
                        self.scroll[2] = 0;
                    }
                    self.deeper = Some(sub);
                }
                Some(_) => self.deeper = None,
                None => {}
            }
            picked = under.or(picked);
        }
        if let Some((entries, _, x, y, size)) = second(self) {
            picked = panel(api, t, None, &entries, (self.scroll[2], x, y), cursor, accent).or(picked);
            inside |= within(cursor, x, y, size);
        }

        // A click on a scroll bar only scrolls.
        if !click || on_bar {
            return;
        }
        match picked {
            Some(Act::Open(_)) => {}
            Some(Act::Note) => self.note(t, &title, &info),
            Some(act) => {
                self.release(api);
                match act {
                    Act::Revive => self.revive(api, target.entity),
                    Act::Drive => self.take_wheel(api, target.entity),
                    Act::Pick => self.start_pick(api, t, &target),
                    Act::Mark(_) | Act::Untag => {
                        let tags = self.tags.get_or_insert_with(load_tags);
                        tags.retain(|k| k.0 != target.model);
                        if let Act::Mark(tag) = act {
                            tags.push((target.model, tag));
                        }
                        save_tags(tags);
                        t.say("Objet memorise");
                    }
                    _ => perform(api, t, act, &target),
                }
                // The weapons stay open: several choices are made in a row.
                if self.sub != Some(Sub::Weapons) {
                    self.chosen = None;
                }
            }
            // Clic a cote : ferme. Clic sur les infos : rien.
            None if !inside => self.chosen = None,
            None => {}
        }
    }

    /// Click or drag on the scroll bar of list `which`, whose rows start at `top`. True if the mouse is on it.
    fn bar(&mut self, which: usize, view: &View, left: f32, top: f32, (x, y): (f32, f32), pressed: bool) -> bool {
        let height = view.rows() as f32 * ROW;
        let over = view.max() > 0 && x >= left + WIDTH - BAR && x <= left + WIDTH && y >= top && y <= top + height;
        if over && pressed {
            self.drag = Some(which);
        }
        if self.drag == Some(which) && view.max() > 0 {
            self.scroll[which] = view.at((y - top) / height);
        }
        over || self.drag == Some(which)
    }

    fn note(&mut self, t: &mut Trainer, title: &str, info: &[String]) {
        use std::io::Write;
        let path = crate::log::folder().join("objets_vus.txt");
        let written = std::fs::OpenOptions::new().create(true).append(true).open(path)
            .and_then(|mut file| writeln!(file, "{title} | {}", info.join(" | ")));
        t.say(if written.is_ok() { "Infos notees" } else { "Ecriture impossible" });
        self.chosen = None;
    }

    unsafe fn revive(&mut self, api: &Api, who: Entity) {
        api.call(RESURRECT_PED, &[E(who)]);
        api.call(REVIVE_INJURED_PED, &[E(who)]);
        restore_health(api, who);
        api.call(CLEAR_PED_TASKS, &[E(who), I(1), I(1)]);
        self.reviving = Some((who, Instant::now()));
    }

    /// Le jeu met un instant : on verifie ensuite s il a vraiment obei.
    unsafe fn check_revival(&mut self, api: &Api, t: &mut Trainer) {
        let Some((who, since)) = self.reviving else { return };
        if since.elapsed().as_secs_f32() < 0.5 {
            return;
        }
        self.reviving = None;
        if !flag(api, DOES_ENTITY_EXIST, who) {
            return;
        }
        let dead = api.call(IS_PED_DEAD_OR_DYING, &[E(who), I(1)])[0] & 0xFF != 0;
        if !dead {
            restore_health(api, who);
        }
        crate::log::write(if dead { "reanimation refusee par le jeu" } else { "personnage reanime" });
        t.say(if dead { "Le jeu refuse de le reanimer" } else { "Personnage reanime" });
    }

    /// Fait descendre le conducteur s il y en a un, puis prend sa place.
    unsafe fn take_wheel(&mut self, api: &Api, car: Entity) {
        let driver = api.call(GET_PED_IN_VEHICLE_SEAT, &[E(car), I(-1i64 as u64)]);
        if driver != [0; 2] && driver != ped(api) {
            eject(api, driver, car);
        }
        self.boarding = Some((car, Instant::now()));
    }

    unsafe fn board(&mut self, api: &Api, t: &mut Trainer) {
        let Some((car, since)) = self.boarding else { return };
        if !flag(api, DOES_ENTITY_EXIST, car) {
            self.boarding = None;
            return;
        }
        let me = ped(api);
        let driver = api.call(GET_PED_IN_VEHICLE_SEAT, &[E(car), I(-1i64 as u64)]);
        let waited = since.elapsed().as_secs_f32();
        if driver == me {
            self.boarding = None;
        } else if driver == [0; 2] {
            api.call(SET_PED_INTO_VEHICLE, &[E(me), E(car), I(-1i64 as u64)]);
        } else if waited > 0.5 {
            // Il s accroche : on interrompt ce qu il fait.
            api.call(CLEAR_PED_TASKS, &[E(driver), I(1), I(1)]);
        }
        if waited > 3.0 && self.boarding.take().is_some() {
            t.say("Impossible de prendre le volant");
        }
    }

    unsafe fn start_pick(&mut self, api: &Api, t: &mut Trainer, target: &Target) {
        if distance_to(api, target.entity) > 4.0 {
            t.say("Approche-toi du vehicule");
        } else {
            api.call(SET_VEHICLE_DOORS_LOCKED, &[E(target.entity), I(1)]);
            t.say("Serrure crochetee");
        }
    }

}

#[cfg(test)]
mod menus {
    use super::*;

    #[test]
    fn the_three_columns_are_on_screen_and_in_a_row() {
        for i in 0..=1000 {
            // Every place a menu can open.
            let left = i as f32 / 1000.0 * (0.995 - WIDTH);
            let [second, third] = columns(left);
            assert!(third > -0.001 && third + WIDTH < 1.0, "{left}");
            // Side by side, in order: the menu is never between the second and the third.
            assert!((left < second && second < third) || (left > second && second > third), "{left}");
        }
    }

    #[test]
    fn every_vehicle_is_in_a_category() {
        let listed: usize = cars_menu().iter().map(|line| match line.1 {
            Act::Open(Sub::CarCategory(category)) => cars().iter().filter(|c| c.0 == category).count(),
            _ => 0,
        }).sum();
        assert_eq!(listed, cars().len());
        assert!(listed > 300);
    }
}

/// Pictures of the README, drawn by the menu's own code (no game needed):
/// SHOWCASE=docs cargo test --release --lib showcase -- --test-threads=1
#[cfg(test)]
mod showcase {
    use super::*;
    use crate::overlay::film::{take, Film};

    fn target(kind: Kind) -> Target {
        Target { kind, entity: [1, 1], at: [0.0; 3], distance: 4.0, part: 0, dead: false, seated: false,
            mine: false, model: 0x6B13B6B43F959856, tag: None, cash: if kind == Kind::Ped { 120 } else { 0 },
            weapon: (kind == Kind::Ped) as u32 }
    }

    /// The menu of `target` with the mouse at `cursor`, `sub` being the open submenu.
    unsafe fn scene(api: &Api, t: &Trainer, target: &Target, sub: Option<Sub>, cursor: (f32, f32)) {
        let accent = ACCENTS[0].1;
        let mut info = vec!["Model 0x6B13B6B43F959856".to_string(), "X -1234.50   Y 5678.20".to_string(),
            "Z 12.30   Heading 90 deg".to_string()];
        let state: &[&str] = match target.kind {
            Kind::Vehicle => &["Engine 100%   Body 92%   Tank 100%", "Locked   Burst tyres 0", "Tracker : basic",
                "WAiNK : sells for ~6650 $ (low 3150 $)", "Registration ~24500 $"],
            _ => &["Health 180 / 200"],
        };
        info.extend(state.iter().map(|s| s.to_string()));
        let list = actions(target, false);
        let (left, top) = (0.06, 0.07);
        // The line that opens the submenu is kept on screen.
        let row = sub.and_then(|s| list.iter().position(|a| matches!(a.1, Act::Open(o) if o == s)));
        let main = view(&list);
        let offset = row.map_or(0, |r| (0..=main.max()).find(|&o| main.range(o).contains(&r)).unwrap_or(0));
        panel(api, t, Some((&title(target), &info)), &list, (offset, left, top), cursor, accent);
        if let Some(sub) = sub {
            let row = row.unwrap() - main.range(offset).start;
            let entries = submenu(sub, target);
            panel(api, t, None, &entries, (0, left + WIDTH + 0.001, top + head(info.len()) + row as f32 * ROW),
                cursor, accent);
        }
    }

    #[test]
    fn showcase() {
        let Some(folder) = std::env::var_os("SHOWCASE").map(std::path::PathBuf::from) else { return };
        let api = crate::vicehook::offline();
        let t = Trainer::default();
        let mut film = Film::new((60, 50, 760, 860));
        // Top of the row holding the entry that opens `sub`, in the main list.
        let row_of = |target: &Target, sub: Sub| {
            let list = actions(target, false);
            let index = list.iter().position(|a| matches!(a.1, Act::Open(s) if s == sub)).unwrap();
            let main = view(&list);
            let offset = (0..=main.max()).find(|&o| main.range(o).contains(&index)).unwrap_or(0);
            let index = index - main.range(offset).start;
            let lines = if target.kind == Kind::Vehicle { 8 } else { 4 };
            0.07 + head(lines) + index as f32 * ROW + ROW / 2.0
        };
        let mut mouse = (0.2, 0.6);
        let mut glide = |film: &mut Film, target: &Target, sub: Option<Sub>, to: (f32, f32), pictures: usize| {
            let from = mouse;
            for i in 1..=pictures {
                let k = (i as f32 / pictures as f32).min(1.0);
                let k = k * k * (3.0 - 2.0 * k);
                mouse = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
                unsafe { scene(&api, &t, target, sub, mouse) };
                film.shoot(&take(), Some(mouse));
            }
        };
        let car = target(Kind::Vehicle);
        let x = 0.06 + WIDTH * 0.5;
        let beside = 0.06 + WIDTH * 1.5;
        glide(&mut film, &car, None, (x, 0.07 + head(3) + ROW * 1.5), 14);
        glide(&mut film, &car, None, (x, row_of(&car, Sub::Doors)), 14);
        glide(&mut film, &car, Some(Sub::Doors), (beside, row_of(&car, Sub::Doors) + ROW * 4.0), 16);
        film.png(&folder.join("vehicle.png"));
        glide(&mut film, &car, Some(Sub::Doors), (beside, row_of(&car, Sub::Doors) + ROW), 8);
        let ped = target(Kind::Ped);
        glide(&mut film, &ped, None, (x, row_of(&ped, Sub::Behave)), 14);
        glide(&mut film, &ped, Some(Sub::Behave), (beside, row_of(&ped, Sub::Behave) + ROW), 14);
        film.png(&folder.join("character.png"));
        let me = target(Kind::Me);
        glide(&mut film, &me, None, (x, row_of(&me, Sub::Police)), 14);
        glide(&mut film, &me, Some(Sub::Police), (beside, row_of(&me, Sub::Police) + ROW * 3.0), 16);
        film.png(&folder.join("myself.png"));
        film.gif(&folder.join("demo.gif"), 6);
    }
}
