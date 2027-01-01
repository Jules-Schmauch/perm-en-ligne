// Fichier généré par outils/gen_gabarits.py : ne pas modifier à la main.
// NB : les 3 dernières figures (chevron, ascension, croix) et les gabarits v2 ont été ajoutés à la main.
pub const NOMS: [&str; 23] = ["angle", "zigzag", "resa_fig", "niveau", "ouverture", "remplacement", "sacrifice5", "bord", "destruction_o", "sacrifice_ouv", "bouclier", "rase", "trois_points", "destruction2", "ligne", "spirale", "neutre", "chevron", "ascension", "croix", "diagonale", "ouverture_fig", "bident"];
pub struct Gab { pub n: i32, pub pts: &'static [(i32, i32)], pub creux: &'static [(i32, i32)], pub cible: Option<(i32, i32)> }
pub static GABARITS: [&[Gab]; 20] = [
  &[
    Gab { n: 0, pts: &[(1, 0), (0, 0), (0, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 0), (0, 1), (1, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 1), (1, 1), (1, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(1, 1), (1, 0), (0, 0)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (0, 1), (1, 2), (0, 3)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 0), (1, 1), (2, 0), (3, 1)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (0, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 0), (0, 1)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(2, 2), (1, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(2, 0), (1, 1), (0, 2)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(3, 0), (0, 0)], creux: &[(1, 0), (2, 0)], cible: None },
    Gab { n: 0, pts: &[(0, 0), (0, 3)], creux: &[(0, 1), (0, 2)], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(0, 1), (0, 0), (1, 0), (0, 3)], creux: &[(0, 2), (1, 1)], cible: None },
    Gab { n: 0, pts: &[(1, 1), (0, 1), (0, 0), (3, 1)], creux: &[(1, 0), (2, 1)], cible: None },
    Gab { n: 0, pts: &[(1, 2), (1, 3), (0, 3), (1, 0)], creux: &[(0, 2), (1, 1)], cible: None },
    Gab { n: 0, pts: &[(2, 0), (3, 0), (3, 1), (0, 0)], creux: &[(1, 0), (2, 1)], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (0, 0), (0, 1), (0, 2), (0, 3)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 0), (0, 1), (1, 1), (2, 1), (3, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 3), (1, 3), (1, 2), (1, 1), (1, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(3, 1), (3, 0), (2, 0), (1, 0), (0, 0)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(4, 0), (3, 0), (1, 0), (0, 0)], creux: &[(2, 0)], cible: None },
    Gab { n: 0, pts: &[(0, 0), (0, 1), (0, 3), (0, 4)], creux: &[(0, 2)], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (1, 1), (0, 2)], creux: &[], cible: Some((1, 2)) },
    Gab { n: 0, pts: &[(0, 0), (1, 0), (2, 1)], creux: &[], cible: Some((2, 0)) },
    Gab { n: 0, pts: &[(0, 2), (0, 1), (1, 0)], creux: &[], cible: Some((0, 0)) },
    Gab { n: 0, pts: &[(2, 1), (1, 1), (0, 0)], creux: &[], cible: Some((0, 1)) },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (0, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 0), (1, 1)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(0, 0), (1, 0), (0, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 1), (0, 0), (1, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(1, 1), (0, 1), (1, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(1, 0), (1, 1), (0, 0)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(0, 0), (0, 1), (1, 2), (2, 2), (3, 1), (3, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 3), (1, 3), (2, 2), (2, 1), (1, 0), (0, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(3, 2), (3, 1), (2, 0), (1, 0), (0, 1), (0, 2)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(2, 0), (1, 0), (0, 1), (0, 2), (1, 3), (2, 3)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(3, 1), (1, 0), (0, 2)], creux: &[(0, 1), (1, 1), (2, 0), (2, 1)], cible: None },
    Gab { n: 0, pts: &[(1, 0), (0, 2), (2, 3)], creux: &[(0, 1), (1, 1), (1, 2), (1, 3)], cible: None },
    Gab { n: 0, pts: &[(0, 1), (2, 2), (3, 0)], creux: &[(1, 1), (1, 2), (2, 1), (3, 1)], cible: None },
    Gab { n: 0, pts: &[(1, 3), (2, 1), (0, 0)], creux: &[(1, 0), (1, 1), (1, 2), (2, 2)], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 1), (1, 0), (0, 1), (1, 2)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(1, 0), (0, 0), (1, 1), (2, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 1), (0, 2), (1, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(1, 1), (2, 1), (1, 0), (0, 1)], creux: &[], cible: None },
  ],
  &[
  ],
  &[
    Gab { n: 3, pts: &[(1, 0), (1, 1), (0, 1)], creux: &[], cible: None },
    Gab { n: 3, pts: &[(0, 0), (1, 0), (1, 1)], creux: &[], cible: None },
    Gab { n: 3, pts: &[(0, 1), (0, 0), (1, 0)], creux: &[], cible: None },
    Gab { n: 3, pts: &[(1, 1), (0, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 4, pts: &[(1, 0), (1, 1), (0, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 5, pts: &[(1, 1), (1, 2), (0, 2), (0, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 5, pts: &[(1, 0), (2, 0), (2, 1), (1, 1), (0, 1)], creux: &[], cible: None },
    Gab { n: 5, pts: &[(0, 1), (0, 0), (1, 0), (1, 1), (1, 2)], creux: &[], cible: None },
    Gab { n: 5, pts: &[(1, 1), (0, 1), (0, 0), (1, 0), (2, 0)], creux: &[], cible: None },
    Gab { n: 6, pts: &[(1, 1), (1, 2), (0, 2), (0, 1), (0, 0), (1, 0)], creux: &[], cible: None },
    Gab { n: 6, pts: &[(1, 0), (2, 0), (2, 1), (1, 1), (0, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 7, pts: &[(1, 1), (1, 2), (0, 2), (0, 1), (0, 0), (1, 0), (2, 0)], creux: &[], cible: None },
    Gab { n: 7, pts: &[(1, 1), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1), (0, 0)], creux: &[], cible: None },
    Gab { n: 7, pts: &[(1, 1), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2)], creux: &[], cible: None },
    Gab { n: 7, pts: &[(1, 1), (0, 1), (0, 0), (1, 0), (2, 0), (2, 1), (2, 2)], creux: &[], cible: None },
    Gab { n: 8, pts: &[(1, 1), (1, 2), (0, 2), (0, 1), (0, 0), (1, 0), (2, 0), (2, 1)], creux: &[], cible: None },
    Gab { n: 8, pts: &[(1, 1), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1), (0, 0), (1, 0)], creux: &[], cible: None },
    Gab { n: 8, pts: &[(1, 1), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1)], creux: &[], cible: None },
    Gab { n: 8, pts: &[(1, 1), (0, 1), (0, 0), (1, 0), (2, 0), (2, 1), (2, 2), (1, 2)], creux: &[], cible: None },
  ],
  &[
  ],
  &[
    Gab { n: 0, pts: &[(1, -1), (0, 0), (1, 1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(-1, -1), (0, 0), (1, -1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(-1, 1), (0, 0), (-1, -1)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(1, 1), (0, 0), (-1, 1)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (0, 0)], creux: &[], cible: None },
    Gab { n: 0, pts: &[(0, 0), (0, 1)], creux: &[], cible: None },
  ],
  &[
    Gab { n: 0, pts: &[(1, 0), (1, 1), (1, 2), (0, 1), (2, 1)], creux: &[], cible: None },
  ],
];

/// Bouclier des règles v2 : 2 points en diagonale (0,0)-(3,3), fermeture creuse (1,1),(2,2).
pub static GAB_BOUCLIER2: [Gab; 2] = [
    Gab { n: 0, pts: &[(0, 0), (3, 3)], creux: &[(1, 1), (2, 2)], cible: None },
    Gab { n: 0, pts: &[(0, 3), (3, 0)], creux: &[(1, 2), (2, 1)], cible: None },
];

// ---------------------------------------------------------------- figures des règles v3 (31 décembre 2026)
/// Ouverture ciblée : O, (0;2), (2;2), avec une fermeture creuse sur les cases traversées.
static BASE_OUVERTURE_FIG: Gab = Gab { n: 0, pts: &[(2, 0), (0, 0), (0, 2)], creux: &[(1, 0), (0, 1)], cible: None };
/// Bident : (-1;2), O, (1;2), avec une fermeture creuse sur les cases traversées.
static BASE_BIDENT: Gab = Gab { n: 0, pts: &[(0, 0), (2, 1), (0, 2)], creux: &[(1, 0), (1, 1), (1, 2)], cible: None };

/// Applique une des 8 symétries du carré (4 rotations, avec ou sans miroir), puis recale en (0,0).
fn symetrie(g: &Gab, k: usize) -> Gab {
    let t = |(r, c): (i32, i32)| -> (i32, i32) {
        let (mut r, mut c) = (r, if k >= 4 { -c } else { c });
        for _ in 0..k % 4 {
            let x = r;
            r = c;
            c = -x;
        }
        (r, c)
    };
    let mut pts: Vec<_> = g.pts.iter().map(|&x| t(x)).collect();
    let mut creux: Vec<_> = g.creux.iter().map(|&x| t(x)).collect();
    let mut cible = g.cible.map(t);
    let tous = || pts.iter().chain(creux.iter()).chain(cible.iter());
    let (mr, mc) = (tous().map(|x| x.0).min().unwrap(), tous().map(|x| x.1).min().unwrap());
    for x in pts.iter_mut().chain(creux.iter_mut()).chain(cible.iter_mut()) {
        x.0 -= mr;
        x.1 -= mc;
    }
    Gab { n: g.n, pts: Box::leak(pts.into_boxed_slice()), creux: Box::leak(creux.into_boxed_slice()), cible }
}

/// Rasage des règles v4 : le crochet de 6 points sans l'une de ses extrémités.
static BASE_RASAGE5: Gab = Gab { n: 0, pts: &[(0, 0), (0, 1), (1, 2), (2, 2), (3, 1)], creux: &[], cible: None };

/// Toutes les figures des règles v3 et v4 : chaque forme existe dans ses 4 rotations ET en miroir.
fn table(version: u8) -> &'static Vec<Vec<Gab>> {
    static T3: std::sync::OnceLock<Vec<Vec<Gab>>> = std::sync::OnceLock::new();
    static T4: std::sync::OnceLock<Vec<Vec<Gab>>> = std::sync::OnceLock::new();
    (if version >= 4 { &T4 } else { &T3 }).get_or_init(|| {
        (0..NOMS.len())
            .map(|nom| {
                let base: Vec<&Gab> = match nom {
                    5 => GABARITS[13].iter().collect(), // remplacement et double destruction ont échangé leurs formes
                    13 => GABARITS[5].iter().collect(),
                    10 => GAB_BOUCLIER2.iter().collect(),
                    11 if version >= 4 => vec![&BASE_RASAGE5],
                    21 => vec![&BASE_OUVERTURE_FIG],
                    22 => vec![&BASE_BIDENT],
                    n if n < GABARITS.len() => GABARITS[n].iter().collect(),
                    _ => vec![],
                };
                let mut vus = std::collections::HashSet::new();
                let mut v = vec![];
                for k in 0..8 {
                    for g in &base {
                        let h = symetrie(g, k);
                        let (mut p, mut c) = (h.pts.to_vec(), h.creux.to_vec());
                        p.sort();
                        c.sort();
                        if vus.insert((p, c, h.cible)) {
                            v.push(h);
                        }
                    }
                }
                v
            })
            .collect()
    })
}

/// Formes d'une figure selon la version des règles (1 à 4).
pub fn gab(nom: usize, version: u8) -> &'static [Gab] {
    if version >= 3 {
        &table(version)[nom]
    } else if nom >= GABARITS.len() {
        &[]
    } else if version == 2 && nom == 10 {
        &GAB_BOUCLIER2
    } else {
        GABARITS[nom]
    }
}
