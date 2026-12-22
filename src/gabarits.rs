// Fichier généré par outils/gen_gabarits.py : ne pas modifier à la main.
pub const NOMS: [&str; 17] = ["angle", "zigzag", "resa_fig", "niveau", "ouverture", "remplacement", "sacrifice5", "bord", "destruction_o", "sacrifice_ouv", "bouclier", "rase", "trois_points", "destruction2", "ligne", "spirale", "neutre"];
pub struct Gab { pub n: i32, pub pts: &'static [(i32, i32)], pub creux: &'static [(i32, i32)], pub cible: Option<(i32, i32)> }
pub static GABARITS: [&[Gab]; 17] = [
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
];
