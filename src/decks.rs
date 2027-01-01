//! Force des figures et decks équilibrés, mesurés en faisant jouer le bot contre lui-même
//! (voir `perm mesurer` dans main.rs). Les deux fichiers sont produits à partir de ces parties.

use crate::gabarits::NOMS;
use crate::partie::id_figure;
use std::sync::OnceLock;

/// Une ligne par figure (« nom valeur ») ou par paire (« nom+nom valeur »).
const FORCES: &str = include_str!("forces.txt");
/// « # niveau » puis un deck par ligne.
const EQUILIBRES: &str = include_str!("decks_equilibres.txt");

struct Forces {
    seules: Vec<f64>,
    paires: Vec<Vec<f64>>,
}

fn forces() -> &'static Forces {
    static F: OnceLock<Forces> = OnceLock::new();
    F.get_or_init(|| {
        let n = NOMS.len();
        let mut f = Forces { seules: vec![0.0; n], paires: vec![vec![0.0; n]; n] };
        for l in FORCES.lines() {
            let Some((a, v)) = l.split_once(' ') else { continue };
            let Ok(v) = v.trim().parse::<f64>() else { continue };
            match a.split_once('+') {
                None => {
                    if let Some(i) = id_figure(a) {
                        f.seules[i as usize] = v;
                    }
                }
                Some((x, y)) => {
                    if let (Some(x), Some(y)) = (id_figure(x), id_figure(y)) {
                        f.paires[x as usize][y as usize] = v;
                        f.paires[y as usize][x as usize] = v;
                    }
                }
            }
        }
        f
    })
}

/// Ce que la figure `x` apporterait à ce deck.
pub fn apport(deck: &[u8], x: u8) -> f64 {
    let f = forces();
    f.seules[x as usize] + deck.iter().map(|&y| f.paires[x as usize][y as usize]).sum::<f64>()
}

/// Les trois niveaux de decks équilibrés.
pub fn equilibres() -> Vec<Vec<Vec<u8>>> {
    let mut v: Vec<Vec<Vec<u8>>> = vec![];
    for l in EQUILIBRES.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        if l.starts_with('#') {
            v.push(vec![]);
        } else if let Some(d) = v.last_mut() {
            d.push(l.split(',').map(|n| id_figure(n).expect("figure")).collect());
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trois_niveaux_de_decks_valides() {
        let v = equilibres();
        assert_eq!(v.len(), 3);
        for n in &v {
            assert!(n.len() >= 8);
            for d in n {
                let mut u = d.clone();
                u.sort();
                u.dedup();
                assert_eq!(u.len(), 5);
            }
        }
        assert!(NOMS.iter().enumerate().any(|(i, _)| apport(&[], i as u8) != 0.0));
    }
}
