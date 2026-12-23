//! Moteur du Jeu de la Perm (port fidèle de outils/perm3.py, règles du 9 décembre 2026).
//! Plateau fini uniquement. Deux joueurs ou plus (les annulations de réservation supposent 2 joueurs).

use crate::gabarits::GABARITS;
use std::fmt::Write as _;

pub type Cell = u16;
pub const AUCUN: i8 = -2;
pub const NEUTRE: i8 = -1;

pub const ANGLE: u8 = 0;
pub const ZIGZAG: u8 = 1;
pub const RESA_FIG: u8 = 2;
pub const NIVEAU: u8 = 3;
pub const OUVERTURE: u8 = 4;
pub const REMPLACEMENT: u8 = 5;
pub const SACRIFICE5: u8 = 6;
pub const BORD: u8 = 7;
pub const DESTRUCTION_O: u8 = 8;
pub const SACRIFICE_OUV: u8 = 9;
pub const BOUCLIER: u8 = 10;
pub const RASE: u8 = 11;
pub const TROIS_POINTS: u8 = 12;
pub const DESTRUCTION2: u8 = 13;
pub const LIGNE: u8 = 14;
pub const SPIRALE: u8 = 15;
pub const NEUTRE_FIG: u8 = 16;
pub const NB_NOMS: usize = 17;

#[derive(Clone, Copy, Debug)]
pub struct Regles {
    pub niveau_base: i32,
    pub plafond_dividende: i32,
    pub niveau_bonus: i32,
    pub zigzag_saute_echeance: bool,
    pub spirale_min: i32,
    pub resa_compte_elle_meme: bool,
    pub trait_sur_point_interdit: bool,
    pub remplacement_bloque_par_reservation_propre: bool,
    pub cibles_propres: bool,
    pub tours_max: Option<i32>,
    /// Le premier point posé par le premier joueur est fermé d'office (compense son avantage).
    pub premier_ferme: bool,
    /// La phase tactique se termine toute seule quand « passer » est la seule action possible.
    pub auto_passer: bool,
}

impl Default for Regles {
    fn default() -> Self {
        Regles {
            niveau_base: 0,
            plafond_dividende: 10,
            niveau_bonus: 4,
            zigzag_saute_echeance: true,
            spirale_min: 4,
            resa_compte_elle_meme: true,
            trait_sur_point_interdit: true,
            remplacement_bloque_par_reservation_propre: false,
            cibles_propres: true,
            tours_max: None,
            premier_ferme: true,
            auto_passer: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Formation,
    Extra,
    ExtraClose,
    Neutre,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Apres {
    Rien,
    Remplacer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effet {
    Detruire(Cell),
    Ouvrir(Cell, u8),
}

#[derive(Clone, Debug)]
pub enum Frame {
    Echeance(u8),
    Tactique(u8),
    Poser { p: u8, n: i32, mode: Mode },
    Reserver { p: u8, n: i32, ligne: bool },
    Detruire { p: u8, n: i32, fixe: Option<Cell>, apres: Apres },
    OuvrirPropres { p: u8, mx: i32, cnt: i32 },
    OuvrirAdv { p: u8, a: u8, k: i32 },
    OuvrirN { p: u8, n: i32 },
    Sacrifier { p: u8, n: i32 },
    Bouclier { p: u8, n: i32 },
    CiblerFig { p: u8 },
    Reaction { owner: u8, effet: Effet, source: u8, apres: Apres },
    Terminer(u8),
    PoserA { p: u8, c: Cell },
    Rase { p: u8, restant: Vec<Cell> },
}

impl Frame {
    pub fn decideur(&self) -> u8 {
        match self {
            Frame::Echeance(p) | Frame::Tactique(p) | Frame::Terminer(p) => *p,
            Frame::Poser { p, .. } | Frame::Reserver { p, .. } | Frame::Detruire { p, .. } => *p,
            Frame::OuvrirPropres { p, .. } | Frame::OuvrirAdv { p, .. } | Frame::OuvrirN { p, .. } => *p,
            Frame::Sacrifier { p, .. } | Frame::Bouclier { p, .. } | Frame::CiblerFig { p } => *p,
            Frame::Reaction { owner, .. } => *owner,
            Frame::PoserA { p, .. } | Frame::Rase { p, .. } => *p,
        }
    }
    pub fn nom(&self) -> &'static str {
        match self {
            Frame::Echeance(_) => "echeance",
            Frame::Tactique(_) => "tactique",
            Frame::Poser { .. } => "poser",
            Frame::Reserver { .. } => "reserver",
            Frame::Detruire { .. } => "detruire",
            Frame::OuvrirPropres { .. } => "ouvrir_propres",
            Frame::OuvrirAdv { .. } => "ouvrir_adv",
            Frame::OuvrirN { .. } => "ouvrir_n",
            Frame::Sacrifier { .. } => "sacrifier",
            Frame::Bouclier { .. } => "bouclier",
            Frame::CiblerFig { .. } => "cibler_fig",
            Frame::Reaction { .. } => "reaction",
            Frame::Terminer(_) => "terminer",
            Frame::PoserA { .. } => "poser_a",
            Frame::Rase { .. } => "rase",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Poser(Cell),
    Former { nom: u8, cases: Vec<Cell>, cible: Option<Cell>, creux: Vec<Cell> },
    Passer,
    Reserver(Cell),
    Annuler(Cell),
    Cibler(Cell),
    Ouvrir(Cell, u8),
    Sacrifier(Cell),
    Bouclier(Cell),
    Figure(u32),
    Stop,
    Utiliser,
    Garder,
}

#[derive(Clone, Debug)]
pub struct Fig {
    pub id: u32,
    pub owner: u8,
    pub nom: u8,
    pub cases: Vec<Cell>,
    pub creux: Vec<Cell>,
}

#[derive(Clone)]
pub struct Jeu {
    pub regles: Regles,
    pub n: usize,
    pub rows: i32,
    pub cols: i32,
    pub decks: Vec<Vec<u8>>,
    pub niveaux: Vec<i32>,
    pub pts: Vec<i8>,
    pub fermes: Vec<u8>,
    pub resa: Vec<u8>,
    pub resa_ligne: Vec<u8>,
    pub boucliers: Vec<bool>,
    pub interdits: Vec<bool>,
    pub naissance: Vec<i32>,
    pub figs: Vec<Fig>,
    pub nid: u32,
    pub creux: Vec<u8>,
    pub dec: Vec<i32>,
    pub zigzag_utilise: u8,
    pub usages: u32,
    pub tour_n: i32,
    pub gagnant: Option<u8>,
    pub nul: bool,
    pub plein: bool,
    pub saute_echeance: bool,
    pub pile: Vec<Frame>,
    pub joueur: u8,
    pub premier: u8,
    pub pf_fait: bool,
}

impl Jeu {
    pub fn new(decks: Vec<Vec<u8>>, rows: i32, cols: i32, regles: Regles, premier: u8) -> Jeu {
        let n = decks.len();
        let m = (rows * cols) as usize;
        let mut j = Jeu {
            regles,
            n,
            rows,
            cols,
            decks,
            niveaux: vec![0; n],
            pts: vec![AUCUN; m],
            fermes: vec![0; m],
            resa: vec![0; m],
            resa_ligne: vec![0; m],
            boucliers: vec![false; m],
            interdits: vec![false; m],
            naissance: vec![0; m],
            figs: Vec::new(),
            nid: 0,
            creux: vec![0; m],
            dec: vec![0; n],
            zigzag_utilise: 0,
            usages: 0,
            tour_n: 0,
            gagnant: None,
            nul: false,
            plein: false,
            saute_echeance: false,
            pile: Vec::new(),
            joueur: premier,
            premier,
            pf_fait: false,
        };
        j.debut_tour(premier);
        j.avancer();
        j
    }

    #[inline]
    pub fn cell(&self, r: i32, c: i32) -> Cell {
        (r * self.cols + c) as Cell
    }
    #[inline]
    pub fn rc(&self, c: Cell) -> (i32, i32) {
        (c as i32 / self.cols, c as i32 % self.cols)
    }
    #[inline]
    pub fn dans(&self, r: i32, c: i32) -> bool {
        r >= 0 && r < self.rows && c >= 0 && c < self.cols
    }
    pub fn nb_cases(&self) -> usize {
        (self.rows * self.cols) as usize
    }
    pub fn fini(&self) -> bool {
        self.gagnant.is_some() || self.nul
    }
    pub fn decideur(&self) -> Option<u8> {
        if self.fini() {
            None
        } else {
            self.pile.last().map(|f| f.decideur())
        }
    }

    pub fn nb_figures(&self, p: u8) -> i32 {
        self.figs.iter().filter(|f| f.owner == p).count() as i32
    }
    pub fn niveau(&self, p: u8) -> i32 {
        let mut bonus = 0;
        if self.figs.iter().any(|f| f.owner == p && f.nom == NIVEAU) {
            if (0..self.n as u8).any(|q| q != p && self.nb_figures(q) > self.nb_figures(p)) {
                bonus = self.regles.niveau_bonus;
            }
        }
        self.niveaux[p as usize] + self.regles.niveau_base + bonus
    }
    #[inline]
    pub fn ferme_par(&self, c: Cell, p: u8) -> bool {
        self.fermes[c as usize] & (1 << p) != 0
    }
    pub fn ouvert(&self, p: u8, c: Cell) -> bool {
        self.pts[c as usize] == p as i8 && !self.ferme_par(c, p)
    }
    pub fn points_ouverts(&self, p: u8) -> Vec<Cell> {
        (0..self.nb_cases() as Cell).filter(|&c| self.ouvert(p, c)).collect()
    }
    pub fn nb_points_ouverts(&self, p: u8) -> i32 {
        (0..self.nb_cases() as Cell).filter(|&c| self.ouvert(p, c)).count() as i32
    }

    // ---------------------------------------------------------------- poser
    pub fn peut_poser(&self, p: u8, c: Cell, remplacement: bool) -> bool {
        let i = c as usize;
        if self.pts[i] != AUCUN || self.creux[i] > 0 {
            return false;
        }
        let autres = self.resa[i] & !(1u8 << p);
        if autres != 0 {
            return false;
        }
        if remplacement && self.regles.remplacement_bloque_par_reservation_propre && self.resa[i] & (1 << p) != 0 {
            return false;
        }
        true
    }
    pub fn case_libre_existe(&self) -> bool {
        (0..self.nb_cases()).any(|i| self.pts[i] == AUCUN && self.creux[i] == 0)
    }

    // ---------------------------------------------------------------- figures et destructions
    fn recalc_creux(&mut self) {
        for x in self.creux.iter_mut() {
            *x = 0;
        }
        for f in &self.figs {
            for &h in &f.creux {
                self.creux[h as usize] += 1;
            }
        }
    }
    fn disloquer<F: Fn(&Fig) -> bool>(&mut self, pred: F) {
        let avant = self.figs.len();
        self.figs.retain(|f| !pred(f));
        if self.figs.len() != avant {
            self.recalc_creux();
        }
    }
    fn detruire_point(&mut self, c: Cell) {
        let i = c as usize;
        if self.pts[i] == AUCUN {
            return;
        }
        self.pts[i] = AUCUN;
        self.fermes[i] = 0;
        self.boucliers[i] = false;
        self.interdits[i] = false;
        self.naissance[i] = 0;
        self.disloquer(|f| f.cases.contains(&c));
    }
    fn ouvrir_point(&mut self, c: Cell, pl: u8) {
        if self.ferme_par(c, pl) {
            self.fermes[c as usize] &= !(1u8 << pl);
            self.disloquer(|f| f.owner == pl && f.cases.contains(&c));
        }
    }
    fn creer_figure(&mut self, p: u8, nom: u8, cases: &[Cell], creux: &[Cell]) {
        for &c in cases {
            self.fermes[c as usize] |= 1 << p;
            self.interdits[c as usize] = false;
        }
        self.figs.push(Fig { id: self.nid, owner: p, nom, cases: cases.to_vec(), creux: creux.to_vec() });
        self.nid += 1;
        for &h in creux {
            self.creux[h as usize] += 1;
        }
    }

    // ---------------------------------------------------------------- victoire
    pub fn appartient(&self, p: u8, c: Cell) -> bool {
        let o = self.pts[c as usize];
        o == p as i8 || (o == NEUTRE && self.ferme_par(c, p))
    }
    pub fn a_carre(&self, p: u8) -> bool {
        // fenêtre 4x4 dont les 12 cases du contour sont à p
        for r0 in 0..=(self.rows - 4) {
            for c0 in 0..=(self.cols - 4) {
                let mut ok = true;
                'v: for i in 0..4 {
                    for k in 0..4 {
                        if i == 0 || i == 3 || k == 0 || k == 3 {
                            if !self.appartient(p, self.cell(r0 + i, c0 + k)) {
                                ok = false;
                                break 'v;
                            }
                        }
                    }
                }
                if ok {
                    return true;
                }
            }
        }
        false
    }

    // ---------------------------------------------------------------- début de tour
    fn debut_tour(&mut self, p: u8) {
        self.joueur = p;
        self.tour_n += 1;
        self.usages = 0;
        self.saute_echeance = false;
        let ouverts = self.nb_points_ouverts(p);
        let niv = self.niveau(p);
        self.dec[p as usize] += 10 + niv + (2 * ouverts).min(self.regles.plafond_dividende);
        let n = self.dec[p as usize] / 10;
        self.pile = vec![Frame::Echeance(p), Frame::Tactique(p), Frame::Poser { p, n, mode: Mode::Formation }];
    }

    // ---------------------------------------------------------------- formations
    fn utilisables(&self, p: u8) -> Vec<bool> {
        let mut u = vec![false; self.nb_cases()];
        for c in 0..self.nb_cases() {
            let o = self.pts[c];
            if o == p as i8 && !self.ferme_par(c as Cell, p) {
                u[c] = true;
            } else if o == NEUTRE && !self.ferme_par(c as Cell, p) && self.naissance[c] != self.tour_n {
                u[c] = true;
            }
        }
        u
    }
    fn disponible(&self, p: u8, nom: u8) -> bool {
        if (nom == ANGLE || nom == OUVERTURE || nom == SACRIFICE5 || nom == NEUTRE_FIG) && self.usages & (1 << nom) != 0 {
            return false;
        }
        if nom == ZIGZAG && self.zigzag_utilise & (1 << p) != 0 {
            return false;
        }
        if nom == NIVEAU && self.figs.iter().any(|f| f.owner == p && f.nom == NIVEAU) {
            return false;
        }
        true
    }
    fn sur_bord(&self, c: Cell) -> bool {
        let (r, k) = self.rc(c);
        r == 0 || r == self.rows - 1 || k == 0 || k == self.cols - 1
    }
    fn valide(&self, p: u8, nom: u8, cases: &[Cell], creux: &[Cell], cible: Option<Cell>) -> bool {
        if self.regles.trait_sur_point_interdit && creux.iter().any(|&h| self.pts[h as usize] != AUCUN) {
            return false;
        }
        if nom == BORD {
            let rs: Vec<i32> = cases.iter().map(|&c| self.rc(c).0).collect();
            let cs: Vec<i32> = cases.iter().map(|&c| self.rc(c).1).collect();
            let une_ligne = rs.iter().all(|&r| r == rs[0]) && (rs[0] == 0 || rs[0] == self.rows - 1);
            let une_col = cs.iter().all(|&c| c == cs[0]) && (cs[0] == 0 || cs[0] == self.cols - 1);
            if !(une_ligne || une_col) {
                return false;
            }
        }
        if nom == DESTRUCTION_O {
            let o = self.pts[cible.unwrap() as usize];
            if o == AUCUN || o == p as i8 || o == NEUTRE {
                return false;
            }
        }
        if nom == SACRIFICE_OUV && cases.iter().any(|&c| self.interdits[c as usize]) {
            return false;
        }
        true
    }

    pub fn formations(&self, p: u8) -> Vec<Action> {
        let u = self.utilisables(p);
        let mut sortie: Vec<Action> = Vec::new();
        let rows = self.rows;
        let cols = self.cols;
        for &nom in &self.decks[p as usize] {
            if !self.disponible(p, nom) {
                continue;
            }
            if nom == NEUTRE_FIG {
                for c in self.points_ouverts(p) {
                    sortie.push(Action::Former { nom, cases: vec![c], cible: None, creux: vec![] });
                }
                continue;
            }
            if nom == LIGNE {
                for r in 0..rows {
                    for k in 0..cols {
                        if !u[self.cell(r, k) as usize] {
                            continue;
                        }
                        for &(dr, dk) in &[(0, 1), (1, 0)] {
                            let (pr, pk) = (r - dr, k - dk);
                            if self.dans(pr, pk) && u[self.cell(pr, pk) as usize] {
                                continue;
                            }
                            let mut longueur = 0;
                            while self.dans(r + dr * longueur, k + dk * longueur)
                                && u[self.cell(r + dr * longueur, k + dk * longueur) as usize]
                            {
                                longueur += 1;
                            }
                            for ln in 3..=longueur {
                                for s in 0..=(longueur - ln) {
                                    let cs: Vec<Cell> =
                                        (0..ln).map(|i| self.cell(r + dr * (s + i), k + dk * (s + i))).collect();
                                    sortie.push(Action::Former { nom, cases: cs, cible: None, creux: vec![] });
                                }
                            }
                        }
                    }
                }
                continue;
            }
            for g in GABARITS[nom as usize].iter() {
                if nom == SPIRALE && g.n < self.regles.spirale_min {
                    continue;
                }
                let (r0, c0) = g.pts[0];
                for r in 0..rows {
                    for k in 0..cols {
                        if !u[self.cell(r, k) as usize] {
                            continue;
                        }
                        let (tr, tc) = (r - r0, k - c0);
                        let mut ok = true;
                        let mut cases: Vec<Cell> = Vec::with_capacity(g.pts.len());
                        for &(a, b) in g.pts.iter() {
                            let (x, y) = (a + tr, b + tc);
                            if !self.dans(x, y) || !u[self.cell(x, y) as usize] {
                                ok = false;
                                break;
                            }
                            cases.push(self.cell(x, y));
                        }
                        if !ok {
                            continue;
                        }
                        let mut creux: Vec<Cell> = Vec::with_capacity(g.creux.len());
                        for &(a, b) in g.creux.iter() {
                            let (x, y) = (a + tr, b + tc);
                            if !self.dans(x, y) {
                                ok = false;
                                break;
                            }
                            creux.push(self.cell(x, y));
                        }
                        if !ok {
                            continue;
                        }
                        let cible = match g.cible {
                            Some((a, b)) => {
                                let (x, y) = (a + tr, b + tc);
                                if !self.dans(x, y) {
                                    continue;
                                }
                                Some(self.cell(x, y))
                            }
                            None => None,
                        };
                        if self.valide(p, nom, &cases, &creux, cible) {
                            cases.sort();
                            creux.sort();
                            sortie.push(Action::Former { nom, cases, cible, creux });
                        }
                    }
                }
            }
        }
        sortie.sort_by(cle_action);
        sortie.dedup();
        sortie
    }

    // ---------------------------------------------------------------- options
    pub fn actions_legales(&self) -> Vec<Action> {
        if self.fini() || self.pile.is_empty() {
            return vec![];
        }
        self.options(self.pile.last().unwrap())
    }

    fn options(&self, f: &Frame) -> Vec<Action> {
        let m = self.nb_cases() as Cell;
        match f {
            Frame::Poser { p, .. } => (0..m).filter(|&c| self.peut_poser(*p, c, false)).map(Action::Poser).collect(),
            Frame::Tactique(p) => {
                let mut v = self.formations(*p);
                v.push(Action::Passer);
                v
            }
            Frame::Reserver { p, ligne, .. } => {
                let mut v = Vec::new();
                for c in 0..m {
                    let i = c as usize;
                    if self.resa[i] & (1 << p) != 0 {
                        continue;
                    }
                    if self.resa[i] & !(1u8 << p) != 0 || (!*ligne && self.pts[i] != AUCUN) {
                        continue;
                    }
                    v.push(Action::Reserver(c));
                }
                for c in 0..m {
                    let i = c as usize;
                    if self.resa[i] & !self.resa_ligne[i] & !(1u8 << p) != 0 {
                        v.push(Action::Annuler(c));
                    }
                }
                v
            }
            Frame::Detruire { fixe, .. } => {
                if let Some(c) = fixe {
                    return if self.pts[*c as usize] != AUCUN { vec![Action::Cibler(*c)] } else { vec![] };
                }
                let p = f.decideur();
                (0..m)
                    .filter(|&c| {
                        let o = self.pts[c as usize];
                        o != AUCUN && (self.regles.cibles_propres || o != p as i8)
                    })
                    .map(Action::Cibler)
                    .collect()
            }
            Frame::OuvrirPropres { p, .. } => {
                let mut v: Vec<Action> = (0..m)
                    .filter(|&c| {
                        let o = self.pts[c as usize];
                        self.ferme_par(c, *p) && (o == *p as i8 || o == NEUTRE)
                    })
                    .map(|c| Action::Ouvrir(c, *p))
                    .collect();
                v.push(Action::Stop);
                v
            }
            Frame::OuvrirAdv { a, .. } => (0..m)
                .filter(|&c| {
                    let o = self.pts[c as usize];
                    self.ferme_par(c, *a) && (o == *a as i8 || o == NEUTRE)
                })
                .map(|c| Action::Ouvrir(c, *a))
                .collect(),
            Frame::OuvrirN { .. } => {
                let mut v = Vec::new();
                for c in 0..m {
                    for pl in 0..self.n as u8 {
                        if self.ferme_par(c, pl) {
                            v.push(Action::Ouvrir(c, pl));
                        }
                    }
                }
                v
            }
            Frame::Sacrifier { p, .. } => {
                (0..m).filter(|&c| self.pts[c as usize] == *p as i8).map(Action::Sacrifier).collect()
            }
            Frame::Bouclier { p, .. } if !(0..m).any(|c| self.pts[c as usize] == *p as i8 && !self.boucliers[c as usize]) => vec![], // tous ses points sont protégés : le reste est facultatif
            Frame::Bouclier { .. } => (0..m)
                .filter(|&c| {
                    let o = self.pts[c as usize];
                    o != AUCUN && o != NEUTRE && !self.boucliers[c as usize]
                })
                .map(Action::Bouclier)
                .collect(),
            Frame::CiblerFig { .. } => self.figs.iter().map(|f| Action::Figure(f.id)).collect(),
            Frame::Reaction { .. } => vec![Action::Utiliser, Action::Garder],
            _ => vec![],
        }
    }

    // ---------------------------------------------------------------- jouer
    pub fn jouer(&mut self, a: &Action) {
        self.appliquer_action(a);
        self.avancer();
    }

    fn pop(&mut self) {
        self.pile.pop();
    }

    fn appliquer_action(&mut self, a: &Action) {
        let top = self.pile.len() - 1;
        let f = self.pile[top].clone();
        match f {
            Frame::Poser { p, n, mode } => {
                if let Action::Poser(c) = a {
                    self.poser(p, *c, mode);
                }
                let n2 = n - 1;
                if n2 <= 0 {
                    self.pop();
                } else if let Frame::Poser { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
            }
            Frame::Tactique(p) => match a {
                Action::Passer => self.pop(),
                _ => self.former(p, a),
            },
            Frame::Reserver { p, n, ligne } => {
                match a {
                    Action::Reserver(c) => {
                        self.resa[*c as usize] |= 1 << p;
                        if ligne {
                            self.resa_ligne[*c as usize] |= 1 << p;
                        } else {
                            self.resa_ligne[*c as usize] &= !(1u8 << p);
                        }
                    }
                    Action::Annuler(c) => {
                        let i = *c as usize;
                        let qs = self.resa[i] & !self.resa_ligne[i] & !(1u8 << p);
                        let q = qs.trailing_zeros() as u8;
                        self.resa[i] &= !(1u8 << q);
                        self.resa_ligne[i] &= !(1u8 << q);
                    }
                    _ => {}
                }
                let n2 = n - 1;
                if n2 <= 0 {
                    self.pop();
                } else if let Frame::Reserver { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
            }
            Frame::Detruire { p, n, apres, .. } => {
                let n2 = n - 1;
                if n2 <= 0 {
                    self.pop();
                } else if let Frame::Detruire { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
                if let Action::Cibler(c) = a {
                    self.demander(p, Effet::Detruire(*c), apres);
                }
            }
            Frame::OuvrirPropres { p, mx, cnt } => match a {
                Action::Stop => {
                    self.pop();
                    self.fin_ouvrir_propres(p, cnt);
                }
                Action::Ouvrir(c, pl) => {
                    self.ouvrir_point(*c, *pl);
                    let cnt2 = cnt + 1;
                    if cnt2 >= mx {
                        self.pop();
                        self.fin_ouvrir_propres(p, cnt2);
                    } else if let Frame::OuvrirPropres { cnt, .. } = &mut self.pile[top] {
                        *cnt = cnt2;
                    }
                }
                _ => {}
            },
            Frame::OuvrirAdv { p, k, .. } => {
                let k2 = k - 1;
                if k2 <= 0 {
                    self.pop();
                } else if let Frame::OuvrirAdv { k, .. } = &mut self.pile[top] {
                    *k = k2;
                }
                if let Action::Ouvrir(c, pl) = a {
                    self.demander(p, Effet::Ouvrir(*c, *pl), Apres::Rien);
                }
            }
            Frame::OuvrirN { p, n } => {
                let n2 = n - 1;
                if n2 <= 0 {
                    self.pop();
                } else if let Frame::OuvrirN { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
                if let Action::Ouvrir(c, pl) = a {
                    self.interdits[*c as usize] = true;
                    self.demander(p, Effet::Ouvrir(*c, *pl), Apres::Rien);
                }
            }
            Frame::Sacrifier { n, .. } => {
                if let Action::Sacrifier(c) = a {
                    self.detruire_point(*c);
                }
                let n2 = n - 1;
                if n2 <= 0 {
                    self.pop();
                } else if let Frame::Sacrifier { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
            }
            Frame::Bouclier { n, .. } => {
                if let Action::Bouclier(c) = a {
                    self.boucliers[*c as usize] = true;
                }
                let n2 = n - 1;
                if n2 <= 0 {
                    self.pop();
                } else if let Frame::Bouclier { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
            }
            Frame::CiblerFig { .. } => {
                self.pop();
                if let Action::Figure(id) = a {
                    let cases = self.figs.iter().find(|f| f.id == *id).map(|f| f.cases.clone()).unwrap_or_default();
                    for c in cases {
                        if self.pts[c as usize] != NEUTRE && self.pts[c as usize] != AUCUN {
                            self.boucliers[c as usize] = true;
                        }
                    }
                }
            }
            Frame::Reaction { effet, source, apres, .. } => {
                self.pop();
                match a {
                    Action::Utiliser => {
                        let c = match effet {
                            Effet::Detruire(c) => c,
                            Effet::Ouvrir(c, _) => c,
                        };
                        self.boucliers[c as usize] = false;
                    }
                    _ => self.appliquer_effet(source, effet, apres),
                }
            }
            _ => {}
        }
    }

    fn poser(&mut self, p: u8, c: Cell, mode: Mode) {
        let i = c as usize;
        if mode == Mode::Neutre {
            self.pts[i] = NEUTRE;
            self.naissance[i] = self.tour_n;
            return;
        }
        self.pts[i] = p as i8;
        match mode {
            Mode::Formation => {
                self.dec[p as usize] -= 10;
                if self.regles.premier_ferme && !self.pf_fait && p == self.premier {
                    self.pf_fait = true;
                    self.fermes[i] |= 1 << p;
                }
            }
            Mode::ExtraClose => self.fermes[i] |= 1 << p,
            _ => {}
        }
    }

    fn demander(&mut self, source: u8, effet: Effet, apres: Apres) {
        let c = match effet {
            Effet::Detruire(c) => c,
            Effet::Ouvrir(c, _) => c,
        };
        let o = self.pts[c as usize];
        if o != AUCUN && self.boucliers[c as usize] && o != source as i8 && o != NEUTRE {
            self.pile.push(Frame::Reaction { owner: o as u8, effet, source, apres });
        } else {
            self.appliquer_effet(source, effet, apres);
        }
    }

    fn appliquer_effet(&mut self, source: u8, effet: Effet, apres: Apres) {
        match effet {
            Effet::Detruire(c) => {
                if self.pts[c as usize] == AUCUN {
                    return;
                }
                self.detruire_point(c);
                if apres == Apres::Remplacer {
                    self.pile.push(Frame::PoserA { p: source, c });
                }
            }
            Effet::Ouvrir(c, pl) => self.ouvrir_point(c, pl),
        }
    }

    fn fin_ouvrir_propres(&mut self, p: u8, cnt: i32) {
        if cnt > 0 {
            for a in (0..self.n as u8).rev() {
                if a != p {
                    self.pile.push(Frame::OuvrirAdv { p, a, k: cnt });
                }
            }
        }
    }

    fn former(&mut self, p: u8, a: &Action) {
        let (nom, cases, cible, creux) = match a {
            Action::Former { nom, cases, cible, creux } => (*nom, cases.clone(), *cible, creux.clone()),
            _ => return,
        };
        if nom == NEUTRE_FIG {
            let c = cases[0];
            self.fermes[c as usize] |= 1 << p;
            self.interdits[c as usize] = false;
            self.usages |= 1 << nom;
            self.pile.push(Frame::Poser { p, n: 1, mode: Mode::Neutre });
            return;
        }
        self.creer_figure(p, nom, &cases, &creux);
        if nom == ANGLE || nom == OUVERTURE || nom == SACRIFICE5 {
            self.usages |= 1 << nom;
        }
        let nb = self.nb_figures(p);
        match nom {
            ANGLE => self.pile.push(Frame::Poser { p, n: 2, mode: Mode::Extra }),
            ZIGZAG => {
                self.zigzag_utilise |= 1 << p;
                self.pile.push(Frame::Terminer(p));
                self.pile.push(Frame::Poser { p, n: nb, mode: Mode::Extra });
            }
            RESA_FIG => {
                let k = nb - if self.regles.resa_compte_elle_meme { 0 } else { 1 };
                self.pile.push(Frame::Reserver { p, n: k, ligne: false });
            }
            OUVERTURE => self.pile.push(Frame::OuvrirPropres { p, mx: 3, cnt: 0 }),
            REMPLACEMENT => self.pile.push(Frame::Detruire { p, n: 1, fixe: None, apres: Apres::Remplacer }),
            SACRIFICE5 => {
                self.pile.push(Frame::Poser { p, n: 5, mode: Mode::Extra });
                self.pile.push(Frame::Sacrifier { p, n: 5 });
            }
            BORD => {
                for c in 0..self.nb_cases() as Cell {
                    let o = self.pts[c as usize];
                    if self.ferme_par(c, p) && (o == p as i8 || o == NEUTRE) && self.sur_bord(c) {
                        self.ouvrir_point(c, p);
                    }
                }
            }
            LIGNE => self.pile.push(Frame::Reserver { p, n: 2 * cases.len() as i32, ligne: true }),
            DESTRUCTION_O => self.pile.push(Frame::Detruire { p, n: 1, fixe: cible, apres: Apres::Rien }),
            SACRIFICE_OUV => {
                self.pile.push(Frame::OuvrirN { p, n: 3 });
                self.pile.push(Frame::Sacrifier { p, n: 2 });
            }
            SPIRALE => {
                self.dec[p as usize] += 3 * cases.len() as i32;
                self.pile.push(Frame::Bouclier { p, n: 3 * cases.len() as i32 });
            }
            BOUCLIER => self.pile.push(Frame::CiblerFig { p }),
            RASE => {
                let restant: Vec<Cell> = (0..self.nb_cases() as Cell).filter(|&c| self.fermes[c as usize] != 0).collect();
                self.pile.push(Frame::Rase { p, restant });
            }
            TROIS_POINTS => self.pile.push(Frame::Poser { p, n: 3, mode: Mode::ExtraClose }),
            DESTRUCTION2 => self.pile.push(Frame::Detruire { p, n: 2, fixe: None, apres: Apres::Rien }),
            _ => {}
        }
    }

    // ---------------------------------------------------------------- résolution automatique
    fn avancer(&mut self) {
        let mut garde = 0;
        while !self.fini() && !self.pile.is_empty() {
            garde += 1;
            if garde > 100000 {
                panic!("boucle infinie dans avancer");
            }
            let top = self.pile.len() - 1;
            match self.pile[top].clone() {
                Frame::Echeance(p) => {
                    self.echeance(p);
                    continue;
                }
                Frame::Terminer(_) => {
                    self.pop();
                    while !self.pile.is_empty() && !matches!(self.pile.last(), Some(Frame::Tactique(_))) {
                        self.pop();
                    }
                    if !self.pile.is_empty() {
                        self.pop();
                    }
                    self.saute_echeance = self.regles.zigzag_saute_echeance;
                    continue;
                }
                Frame::PoserA { p, c } => {
                    self.pop();
                    if self.peut_poser(p, c, true) {
                        self.pts[c as usize] = p as i8;
                    }
                    continue;
                }
                Frame::Rase { p, restant } => {
                    if restant.is_empty() {
                        self.pop();
                        continue;
                    }
                    let c = restant[0];
                    if let Frame::Rase { restant, .. } = &mut self.pile[top] {
                        restant.remove(0);
                    }
                    if self.pts[c as usize] != AUCUN && self.fermes[c as usize] != 0 {
                        self.demander(p, Effet::Detruire(c), Apres::Rien);
                    }
                    continue;
                }
                _ => {}
            }
            let f = self.pile[top].clone();
            let opts = self.options(&f);
            if opts.is_empty() {
                self.pop();
                if let Frame::Poser { n, .. } = f {
                    if n > 0 {
                        self.plein = true;
                    }
                }
                continue;
            }
            let libre = !matches!(f, Frame::Reaction { .. }) && (self.regles.auto_passer || !matches!(f, Frame::Tactique(_)));
            if opts.len() == 1 && libre {
                let a = opts[0].clone();
                self.appliquer_action(&a);
                continue;
            }
            break;
        }
    }

    fn echeance(&mut self, p: u8) {
        self.pop();
        if !self.saute_echeance && self.a_carre(p) {
            self.gagnant = Some(p);
            self.pile.clear();
            return;
        }
        if self.plein || !self.case_libre_existe() {
            self.nul = true;
            self.pile.clear();
            return;
        }
        if let Some(tm) = self.regles.tours_max {
            if self.tour_n >= tm {
                self.nul = true;
                self.pile.clear();
                return;
            }
        }
        self.plein = false;
        self.debut_tour((p + 1) % self.n as u8);
    }

    // ---------------------------------------------------------------- texte canonique (tests croisés avec Python)
    pub fn texte_action(&self, a: &Action) -> String {
        let rc = |c: Cell| {
            let (r, k) = self.rc(c);
            format!("{},{}", r, k)
        };
        let liste = |v: &Vec<Cell>| v.iter().map(|&c| rc(c)).collect::<Vec<_>>().join(";");
        match a {
            Action::Poser(c) => format!("poser {}", rc(*c)),
            Action::Former { nom, cases, cible, creux } => format!(
                "former {} {} | {} | {}",
                crate::gabarits::NOMS[*nom as usize],
                liste(cases),
                cible.map(|c| rc(c)).unwrap_or("-".to_string()),
                liste(creux)
            ),
            Action::Passer => "passer".into(),
            Action::Reserver(c) => format!("reserver {}", rc(*c)),
            Action::Annuler(c) => format!("annuler {}", rc(*c)),
            Action::Cibler(c) => format!("cibler {}", rc(*c)),
            Action::Ouvrir(c, p) => format!("ouvrir {} {}", rc(*c), p),
            Action::Sacrifier(c) => format!("sacrifier {}", rc(*c)),
            Action::Bouclier(c) => format!("bouclier {}", rc(*c)),
            Action::Figure(id) => format!("figure {}", id),
            Action::Stop => "stop".into(),
            Action::Utiliser => "utiliser".into(),
            Action::Garder => "garder".into(),
        }
    }

    pub fn texte_etat(&self) -> String {
        let mut s = String::new();
        for c in 0..self.nb_cases() {
            let (r, k) = self.rc(c as Cell);
            let o = self.pts[c];
            if o != AUCUN {
                let _ = write!(
                    s,
                    "pt {},{} {} f{} {}{} n{}\n",
                    r,
                    k,
                    o,
                    self.fermes[c],
                    if self.boucliers[c] { "B" } else { "-" },
                    if self.interdits[c] { "I" } else { "-" },
                    self.naissance[c]
                );
            }
            if self.resa[c] != 0 {
                let _ = write!(s, "resa {},{} {} {}\n", r, k, self.resa[c], self.resa_ligne[c]);
            }
        }
        let mut figs: Vec<String> = self
            .figs
            .iter()
            .map(|f| {
                let rc = |v: &Vec<Cell>| v.iter().map(|&c| format!("{},{}", self.rc(c).0, self.rc(c).1)).collect::<Vec<_>>().join(";");
                format!("fig {} {} {} | {}", f.owner, crate::gabarits::NOMS[f.nom as usize], rc(&f.cases), rc(&f.creux))
            })
            .collect();
        figs.sort();
        for f in figs {
            s.push_str(&f);
            s.push('\n');
        }
        let _ = write!(
            s,
            "dec {:?} joueur {} tour {} gagnant {:?} nul {} plein {} saute {} zz {} usages {} pile {}",
            self.dec,
            self.joueur,
            self.tour_n,
            self.gagnant,
            self.nul,
            self.plein,
            self.saute_echeance,
            self.zigzag_utilise,
            self.usages,
            self.pile.len()
        );
        if let Some(f) = self.pile.last() {
            let _ = write!(s, " top {} {}", f.nom(), f.decideur());
        }
        s
    }
}

fn cle_action(a: &Action, b: &Action) -> std::cmp::Ordering {
    format!("{:?}", a).cmp(&format!("{:?}", b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn premier_point_ferme() {
        let d: Vec<u8> = vec![0, 14, 2, 1, 9];
        for premier in 0..2u8 {
            let mut j = Jeu::new(vec![d.clone(), d.clone()], 12, 12, Regles::default(), premier);
            let a = j.actions_legales().into_iter().find(|a| matches!(a, Action::Poser(_))).unwrap();
            let c = if let Action::Poser(c) = a { c } else { unreachable!() };
            j.jouer(&a);
            assert!(j.ferme_par(c, premier), "le premier point du premier joueur doit être fermé");
            // jusqu'au premier point du second joueur : il reste ouvert
            let mut guard = 0;
            while j.decideur() != Some(1 - premier) && guard < 50 {
                let a = j.actions_legales()[0].clone();
                j.jouer(&a);
                guard += 1;
            }
            let a = j.actions_legales().into_iter().find(|a| matches!(a, Action::Poser(_))).unwrap();
            let c2 = if let Action::Poser(c) = a { c } else { unreachable!() };
            j.jouer(&a);
            assert!(!j.ferme_par(c2, 1 - premier));
        }
        let mut r = Regles::default();
        r.premier_ferme = false;
        let mut j = Jeu::new(vec![d.clone(), d.clone()], 12, 12, r, 0);
        let a = j.actions_legales().into_iter().find(|a| matches!(a, Action::Poser(_))).unwrap();
        let c = if let Action::Poser(c) = a { c } else { unreachable!() };
        j.jouer(&a);
        assert!(!j.ferme_par(c, 0));
    }

    #[test]
    fn neutre_dans_une_figure() {
        let d: Vec<u8> = vec![ANGLE, LIGNE, NEUTRE_FIG, ZIGZAG, NIVEAU];
        let mut j = Jeu::new(vec![d.clone(), d.clone()], 12, 12, Regles::default(), 0);
        let p = j.decideur().unwrap();
        for &c in &[j.cell(5, 5), j.cell(5, 6)] {
            j.pts[c as usize] = p as i8;
        }
        let n = j.cell(6, 5);
        j.pts[n as usize] = NEUTRE;
        j.naissance[n as usize] = -5;
        j.pile = vec![Frame::Tactique(p)];
        let fs = j.formations(p);
        let ok = fs.iter().any(|a| matches!(a, Action::Former { nom, cases, .. } if *nom == ANGLE && cases.contains(&n)));
        assert!(ok, "angle avec le point neutre absent des formations");
    }

    #[test]
    fn bouclier_facultatif_si_tous_proteges() {
        let d: Vec<u8> = vec![SPIRALE, LIGNE, ANGLE, ZIGZAG, NIVEAU];
        let mut j = Jeu::new(vec![d.clone(), d.clone()], 12, 12, Regles::default(), 0);
        let p = j.decideur().unwrap();
        let (a, b, o) = (j.cell(2, 2), j.cell(2, 3), j.cell(8, 8));
        j.pts[a as usize] = p as i8;
        j.pts[b as usize] = p as i8;
        j.pts[o as usize] = (1 - p) as i8;
        j.boucliers[a as usize] = true;
        j.pile = vec![Frame::Tactique(p), Frame::Bouclier { p, n: 6 }];
        // b n'est pas protégé : on doit encore placer des boucliers
        assert!(j.actions_legales().iter().any(|x| matches!(x, Action::Bouclier(_))));
        j.boucliers[b as usize] = true;
        // tous mes points sont protégés : plus rien d'obligatoire, la pile retombe sur la tactique
        j.avancer();
        assert!(!j.pile.iter().any(|f| matches!(f, Frame::Bouclier { .. })), "la pile des boucliers aurait dû se vider");
        assert!(!j.boucliers[o as usize], "aucun bouclier forcé sur l'adversaire");
    }
}
