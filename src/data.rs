//! Listes integrees a la DLL : vehicules, meteos, lieux (donnees de Kerosene, voir data/).

#![allow(dead_code)]

const VEHICLES: &str = include_str!("../data/vehicles.txt");
const WEATHER: &str = include_str!("../data/weather_types.inc");
const PEDS: &str = include_str!("../data/peds.txt");

/// Cle 64 bits d'un modele : moitie basse de MurmurHash3 x64 128 du nom en minuscules.
pub fn model_key(name: &str) -> u64 {
    fn fmix(mut k: u64) -> u64 {
        k ^= k >> 33;
        k = k.wrapping_mul(0xff51afd7ed558ccd);
        k ^= k >> 33;
        k = k.wrapping_mul(0xc4ceb9fe1a85ec53);
        k ^ (k >> 33)
    }
    const C1: u64 = 0x87c37b91114253d5;
    const C2: u64 = 0x4cf5ad432745937f;
    let data = name.to_ascii_lowercase().into_bytes();
    let (mut h1, mut h2) = (0u64, 0u64);
    let mut blocks = data.chunks_exact(16);
    for b in &mut blocks {
        let k1 = u64::from_le_bytes(b[..8].try_into().unwrap());
        let k2 = u64::from_le_bytes(b[8..].try_into().unwrap());
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 = h1.rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52dce729);
        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 = h2.rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x38495ab5);
    }
    let mut tail = [0u8; 16];
    tail[..blocks.remainder().len()].copy_from_slice(blocks.remainder());
    let k1 = u64::from_le_bytes(tail[..8].try_into().unwrap());
    let k2 = u64::from_le_bytes(tail[8..].try_into().unwrap());
    h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    h1 ^= data.len() as u64;
    h2 ^= data.len() as u64;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    fmix(h1).wrapping_add(fmix(h2))
}

/// Empreinte "joaat" des noms de meteo.
pub fn joaat(name: &str) -> u32 {
    let mut h = 0u32;
    for b in name.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines().filter(|l| !l.starts_with('#') && !l.is_empty())
}

/// (categorie, nom affiche, cle du modele)
pub fn vehicles() -> Vec<(&'static str, String, u64)> {
    models(VEHICLES)
}

pub fn peds() -> Vec<(&'static str, String, u64)> {
    models(PEDS)
}

fn models(text: &'static str) -> Vec<(&'static str, String, u64)> {
    lines(text)
        .filter_map(|line| {
            let mut f = line.split('|');
            let (category, model) = (f.next()?, f.next()?);
            let given = f.next().and_then(|k| u64::from_str_radix(k.trim_start_matches("0x"), 16).ok());
            let title = f.next()
                .and_then(|extra| extra.split(';').next())
                .and_then(|t| t.strip_prefix("title=").or_else(|| t.strip_prefix("name=")));
            Some((category, title.unwrap_or(model).to_string(), given.unwrap_or_else(|| model_key(model))))
        })
        .collect()
}

/// (nom affiche, empreinte)
pub fn weathers() -> Vec<(&'static str, u32)> {
    WEATHER
        .lines()
        .filter_map(|line| {
            let line = line.trim().strip_prefix("{\"")?;
            let mut f = line.split('"');
            let id = f.next()?;
            let name = f.nth(1)?;
            Some((name, joaat(id)))
        })
        .collect()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_lists() {
        // Cle confirmee en jeu par les auteurs de Kerosene.
        assert_eq!(model_key("player_story000_00"), 0x6B13B6B43F959856);
        assert!(vehicles().len() > 300);
        assert!(weathers().len() > 100);
    }
}
