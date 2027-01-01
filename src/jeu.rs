//! Moteur du Jeu de la Perm (port fidèle de outils/perm3.py, règles du 9 décembre 2026).
//! Plateau fini uniquement. Deux joueurs ou plus (les annulations de réservation supposent 2 joueurs).

use crate::gabarits::gab;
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
pub const CHEVRON: u8 = 17;
pub const ASCENSION: u8 = 18;
pub const CROIX: u8 = 19;
pub const DIAGONALE: u8 = 20;
pub const OUVERTURE_FIG: u8 = 21;
pub const BIDENT: u8 = 22;
#[cfg(test)]
pub const NB_NOMS: usize = 23;
/// Nombre de lignes et de colonnes grisées proposées de chaque côté quand on débloque des cases.
pub const MARGE_DEBLOCAGE: i32 = 5;

pub fn permanente(nom: u8) -> bool {
    nom == NIVEAU || nom == ASCENSION || nom == CROIX || nom == BIDENT
}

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
    /// Règles du 28 décembre 2026 (figures retouchées, croissance du plateau, nouvelles figures, choix de dislocation…).
    pub v2: bool,
    /// Règles du 31 décembre 2026 (miroirs, diagonale, ouverture ciblée, bident, ascension par points ouverts…).
    pub v3: bool,
    /// Règles du 1er janvier 2027 (zigzag répétable, rasage à 5 points, bord pour soi, diagonale définitive).
    pub v4: bool,
}

/// Version des règles des nouvelles parties.
pub const VERSION: u8 = 4;

impl Regles {
    /// Règles du 31 décembre 2026.
    pub fn v3() -> Regles {
        Regles { v4: false, ..Regles::default() }
    }
    /// Règles du 28 décembre 2026 (relecture des parties enregistrées avant la v3).
    pub fn v2() -> Regles {
        Regles { v3: false, v4: false, ..Regles::default() }
    }
    pub fn version(&self) -> u8 {
        if self.v4 {
            4
        } else if self.v3 {
            3
        } else if self.v2 {
            2
        } else {
            1
        }
    }
    /// Règles d'avant le 28 décembre 2026 (relecture des anciennes parties, tests croisés avec Python).
    pub fn anciennes() -> Regles {
        Regles { plafond_dividende: 10, v2: false, v3: false, v4: false, premier_ferme: false, auto_passer: false, ..Regles::default() }
    }
}

impl Default for Regles {
    fn default() -> Self {
        Regles {
            niveau_base: 0,
            plafond_dividende: 0,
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
            v2: true,
            v3: true,
            v4: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    Formation,
    Extra,
    ExtraClose,
    Neutre,
    Restitue,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Apres {
    Rien,
    Remplacer,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Effet {
    Detruire(Cell),
    Ouvrir(Cell, u8),
}

#[derive(Clone, Hash, Debug)]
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
    Disloc { p: u8, c: Cell, pl: u8 },
    /// Choisir la figure dont tous les points seront ouverts (`exclue` : celle qu'on vient de former).
    CiblerOuvrir { p: u8, exclue: u32 },
    /// Ouvre un à un les points d'une figure ; `garder` retient le choix de dislocation déjà fait.
    OuvrirFig { p: u8, pl: u8, restant: Vec<Cell>, garder: Option<bool> },
    /// Bord (v4) : ouvre un à un ses propres points du bord ; une seule question par figure.
    OuvrirBord { p: u8, restant: Vec<Cell> },
    /// Débloquer (et réserver) des cases hors du plateau.
    Debloquer { p: u8, n: i32 },
    /// Bident : un bouclier ou une réservation après chaque point placé.
    Bident { p: u8 },
}

impl Frame {
    pub fn decideur(&self) -> u8 {
        match self {
            Frame::Echeance(p) | Frame::Tactique(p) | Frame::Terminer(p) => *p,
            Frame::Poser { p, .. } | Frame::Reserver { p, .. } | Frame::Detruire { p, .. } => *p,
            Frame::OuvrirPropres { p, .. } | Frame::OuvrirAdv { p, .. } | Frame::OuvrirN { p, .. } => *p,
            Frame::Sacrifier { p, .. } | Frame::Bouclier { p, .. } | Frame::CiblerFig { p } => *p,
            Frame::Reaction { owner, .. } => *owner,
            Frame::PoserA { p, .. } | Frame::Rase { p, .. } | Frame::Disloc { p, .. } => *p,
            Frame::CiblerOuvrir { p, .. } | Frame::OuvrirFig { p, .. } | Frame::OuvrirBord { p, .. } | Frame::Debloquer { p, .. } | Frame::Bident { p } => *p,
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
            Frame::Disloc { .. } => "disloc",
            Frame::CiblerOuvrir { .. } => "cibler_ouvrir",
            Frame::OuvrirFig { .. } => "ouvrir_fig",
            Frame::OuvrirBord { .. } => "ouvrir_bord",
            Frame::Debloquer { .. } => "debloquer",
            Frame::Bident { .. } => "bident",
        }
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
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
    Disloquer,
    Pointille,
    Debloquer(Cell),
}

#[derive(Clone, Debug)]
pub struct Fig {
    pub id: u32,
    pub owner: u8,
    pub nom: u8,
    pub cases: Vec<Cell>,
    pub creux: Vec<Cell>,
    /// Figure dont un point a été ouvert sans la disloquer (trait en pointillés).
    pub pointille: bool,
    /// Points retirés de la figure (la croix n'est disloquée qu'au deuxième).
    pub retires: i32,
}

#[derive(Clone)]
pub struct Jeu {
    pub regles: Regles,
    pub n: usize,
    pub rows: i32,
    pub cols: i32,
    pub decks: Vec<Vec<u8>>,
    pub niveaux: Vec<i32>,
    /// Cases qui font partie du plateau (v3 : le plateau peut avoir une forme irrégulière).
    pub existe: Vec<bool>,
    /// Position de l'ancienne case (0,0) : sert à suivre une case quand le plateau change de taille.
    pub origine: (i32, i32),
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
    /// Sacrifice5 (v2) : états (fermé, bouclier) des points retirés, à restituer.
    pub restes: Vec<(bool, bool)>,
    pub deplace: bool,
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
            existe: vec![true; m],
            origine: (0, 0),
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
            restes: Vec::new(),
            deplace: false,
        };
        j.debut_tour(premier);
        j.avancer();
        j
    }

    /// Niveaux de départ (handicap en décans), à appeler juste après `new`.
    pub fn definir_niveaux(&mut self, v: Vec<i32>) {
        if v.len() != self.n || v.iter().all(|&x| x == 0) {
            return;
        }
        self.niveaux = v;
        self.dec = vec![0; self.n];
        self.tour_n = 0;
        let p = self.premier;
        self.debut_tour(p);
        self.avancer();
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
    /// La case (r,c) fait-elle partie du plateau ?
    #[inline]
    pub fn existe_en(&self, r: i32, c: i32) -> bool {
        self.dans(r, c) && self.existe[(r * self.cols + c) as usize]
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
    #[allow(dead_code)]
    pub fn points_ouverts(&self, p: u8) -> Vec<Cell> {
        (0..self.nb_cases() as Cell).filter(|&c| self.ouvert(p, c)).collect()
    }
    pub fn nb_points_ouverts(&self, p: u8) -> i32 {
        (0..self.nb_cases() as Cell).filter(|&c| self.ouvert(p, c)).count() as i32
    }

    // ---------------------------------------------------------------- poser
    pub fn peut_poser(&self, p: u8, c: Cell, remplacement: bool) -> bool {
        let i = c as usize;
        if self.pts[i] != AUCUN || self.creux[i] > 0 || !self.existe[i] {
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
        (0..self.nb_cases()).any(|i| self.existe[i] && self.pts[i] == AUCUN && self.creux[i] == 0)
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
    /// Retire une figure ; la croix ouvre alors tous les points qui la constituaient.
    fn disloquer_fig(&mut self, id: u32) {
        let f = match self.figs.iter().find(|f| f.id == id) {
            Some(f) => f.clone(),
            None => return,
        };
        self.figs.retain(|g| g.id != id);
        self.recalc_creux();
        if self.regles.v2 && f.nom == CROIX {
            for &c in &f.cases {
                self.fermes[c as usize] &= !(1u8 << f.owner);
            }
        }
    }
    /// Un point d'une figure est retiré (détruit, ou ouvert avec dislocation).
    fn retirer_de_figures(&mut self, c: Cell, owner: Option<u8>) {
        let ids: Vec<(u32, u8)> = self
            .figs
            .iter()
            .filter(|f| f.cases.contains(&c) && owner.map_or(true, |o| f.owner == o))
            .map(|f| (f.id, f.nom))
            .collect();
        for (id, nom) in ids {
            if self.regles.v2 && nom == CROIX {
                let mut fini = false;
                if let Some(f) = self.figs.iter_mut().find(|f| f.id == id) {
                    f.retires += 1;
                    fini = f.retires >= 2;
                }
                if fini {
                    self.disloquer_fig(id);
                }
            } else {
                self.disloquer_fig(id);
            }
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
        self.retirer_de_figures(c, None);
    }
    /// Ouvre un point. `opener` est le joueur qui ouvre : en v2 il choisit si la figure est disloquée.
    fn ouvrir_point(&mut self, opener: u8, c: Cell, pl: u8) {
        if !self.ferme_par(c, pl) {
            return;
        }
        self.fermes[c as usize] &= !(1u8 << pl);
        if !self.regles.v2 {
            self.disloquer(|f| f.owner == pl && f.cases.contains(&c));
            return;
        }
        if !self.figs.iter().any(|f| f.owner == pl && f.cases.contains(&c)) {
            return;
        }
        if self.regles.v3 {
            // choix déjà fait pour cette figure, ou choix sans intérêt : on ne pose pas la question
            let deja = match self.pile.last() {
                Some(Frame::OuvrirFig { garder, .. }) => *garder,
                Some(Frame::OuvrirBord { .. }) if self.figs.iter().filter(|f| f.owner == pl && f.cases.contains(&c)).all(|f| f.pointille) => Some(true),
                _ => None,
            };
            if let Some(g) = deja {
                self.resoudre_disloc(c, pl, !g);
                return;
            }
            if !self.dislocation_utile(c, pl) {
                self.resoudre_disloc(c, pl, true);
                return;
            }
        }
        self.pile.push(Frame::Disloc { p: opener, c, pl });
    }
    /// Garder une figure ouverte n'a d'intérêt que si un deck compte les figures ou en cible une entière,
    /// ou si la figure est permanente (la disloquer lui ferait perdre son effet).
    fn dislocation_utile(&self, c: Cell, pl: u8) -> bool {
        const COMPTENT: [u8; 5] = [ZIGZAG, RESA_FIG, NIVEAU, BOUCLIER, OUVERTURE_FIG];
        self.decks.iter().any(|d| d.iter().any(|n| COMPTENT.contains(n)))
            || self.figs.iter().any(|f| f.owner == pl && permanente(f.nom) && f.cases.contains(&c))
    }
    fn resoudre_disloc(&mut self, c: Cell, pl: u8, disloquer: bool) {
        if disloquer {
            self.retirer_de_figures(c, Some(pl));
        } else {
            for f in self.figs.iter_mut() {
                if f.owner == pl && f.cases.contains(&c) {
                    f.pointille = true;
                }
            }
        }
    }
    fn creer_figure(&mut self, p: u8, nom: u8, cases: &[Cell], creux: &[Cell]) {
        if self.regles.v3 {
            // des points d'une figure en pointillés resservent : ils appartiennent alors aux deux figures.
            // (Seule exception : reformer la même figure sur les mêmes points remplace l'ancienne.)
            let mut tri = cases.to_vec();
            tri.sort();
            self.disloquer(|f| {
                let mut a = f.cases.clone();
                a.sort();
                f.owner == p && f.nom == nom && a == tri
            });
        } else if self.regles.v2 {
            // des points d'une figure en pointillés resservent : cette ancienne figure disparaît
            let ids: Vec<u32> = self
                .figs
                .iter()
                .filter(|f| f.owner == p && f.pointille && f.cases.iter().any(|c| cases.contains(c)))
                .map(|f| f.id)
                .collect();
            for id in ids {
                self.figs.retain(|g| g.id != id);
            }
            self.recalc_creux();
        }
        for &c in cases {
            self.fermes[c as usize] |= 1 << p;
            self.interdits[c as usize] = false;
        }
        self.figs.push(Fig { id: self.nid, owner: p, nom, cases: cases.to_vec(), creux: creux.to_vec(), pointille: false, retires: 0 });
        self.nid += 1;
        for &h in creux {
            self.creux[h as usize] += 1;
        }
    }

    // ---------------------------------------------------------------- victoire
    pub fn appartient(&self, p: u8, c: Cell) -> bool {
        let o = self.pts[c as usize];
        o == p as i8 || (o == NEUTRE && (self.regles.v2 || self.ferme_par(c, p)))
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
        if self.ascension_active(p) {
            self.dec[p as usize] += 2 * ouverts;
        }
        let n = self.dec[p as usize] / 10;
        self.pile = vec![Frame::Echeance(p), Frame::Tactique(p), Frame::Poser { p, n, mode: Mode::Formation }];
    }

    /// Ascension (v3) : +2 décans par point ouvert à la décantation.
    pub fn ascension_active(&self, p: u8) -> bool {
        self.regles.v3 && self.figs.iter().any(|f| f.owner == p && f.nom == ASCENSION)
    }

    // ---------------------------------------------------------------- formations
    pub fn utilisables(&self, p: u8) -> Vec<bool> {
        let mut u = vec![false; self.nb_cases()];
        for c in 0..self.nb_cases() {
            let o = self.pts[c];
            if o == p as i8 && !self.ferme_par(c as Cell, p) {
                u[c] = true;
            } else if o == NEUTRE && !self.ferme_par(c as Cell, p) && (self.regles.v3 || self.naissance[c] != self.tour_n) {
                u[c] = true;
            }
        }
        u
    }
    pub fn disponible(&self, p: u8, nom: u8) -> bool {
        if (nom == ANGLE || (nom == BORD && self.regles.v4) || nom == OUVERTURE || nom == SACRIFICE5 || nom == NEUTRE_FIG || nom == OUVERTURE_FIG) && self.usages & (1 << nom) != 0 {
            return false;
        }
        if nom == ZIGZAG && !self.regles.v4 && self.zigzag_utilise & (1 << p) != 0 {
            return false;
        }
        if (nom == NIVEAU || (self.regles.v2 && (nom == ASCENSION || nom == CROIX || nom == BIDENT)))
            && self.figs.iter().any(|f| f.owner == p && f.nom == nom)
        {
            return false;
        }
        if self.regles.v2 && nom == TROIS_POINTS && self.usages & (1 << nom) != 0 {
            return false;
        }
        true
    }
    fn sur_bord(&self, c: Cell) -> bool {
        let (r, k) = self.rc(c);
        [(0, 1), (1, 0), (0, -1), (-1, 0)].iter().any(|&(a, b)| !self.existe_en(r + a, k + b))
    }
    fn valide(&self, p: u8, nom: u8, cases: &[Cell], creux: &[Cell], cible: Option<Cell>) -> bool {
        if self.regles.trait_sur_point_interdit && creux.iter().any(|&h| self.pts[h as usize] != AUCUN) {
            return false;
        }
        if nom == BORD {
            // toute la figure (trou compris) longe le même côté du plateau
            let toutes: Vec<(i32, i32)> = cases.iter().chain(creux.iter()).map(|&c| self.rc(c)).collect();
            let horizontale = toutes.iter().all(|x| x.0 == toutes[0].0);
            let cotes: [(i32, i32); 2] = if horizontale { [(-1, 0), (1, 0)] } else { [(0, -1), (0, 1)] };
            if !cotes.iter().any(|&(a, b)| toutes.iter().all(|&(r, k)| !self.existe_en(r + a, k + b))) {
                return false;
            }
        }
        if nom == DESTRUCTION_O {
            let o = self.pts[cible.unwrap() as usize];
            if o == AUCUN || o == p as i8 || o == NEUTRE {
                return false;
            }
        }
        if !self.regles.v2 && nom == SACRIFICE_OUV && cases.iter().any(|&c| self.interdits[c as usize]) {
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
                let v3 = self.regles.v3; // v3 : un point neutre peut aussi servir à former cette figure
                for c in (0..self.nb_cases() as Cell).filter(|&c| self.ouvert(p, c) || (v3 && u[c as usize])) {
                    sortie.push(Action::Former { nom, cases: vec![c], cible: None, creux: vec![] });
                }
                continue;
            }
            if nom == LIGNE || nom == DIAGONALE {
                let sens = if nom == LIGNE { [(0, 1), (1, 0)] } else { [(1, 1), (1, -1)] };
                for r in 0..rows {
                    for k in 0..cols {
                        if !u[self.cell(r, k) as usize] {
                            continue;
                        }
                        for &(dr, dk) in &sens {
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
            for g in gab(nom as usize, self.regles.version()).iter() {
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
                            if !self.existe_en(x, y) {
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
        sortie.sort();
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
            Frame::Poser { mode: Mode::Restitue, .. } if self.restes.is_empty() => vec![],
            Frame::Poser { p, .. } => (0..m).filter(|&c| self.peut_poser(*p, c, false)).map(Action::Poser).collect(),
            Frame::Disloc { .. } => vec![Action::Disloquer, Action::Pointille],
            Frame::Tactique(p) => {
                let mut v = self.formations(*p);
                v.push(Action::Passer);
                v
            }
            Frame::Reserver { p, ligne, .. } => {
                let mut v = Vec::new();
                for c in 0..m {
                    let i = c as usize;
                    if !self.existe[i] {
                        continue;
                    }
                    if self.resa[i] & (1 << p) != 0 && !(self.regles.v2 && *ligne && self.resa_ligne[i] & (1 << p) == 0) {
                        continue; // v2 : une ligne peut rendre irréversible une réservation à soi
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
            Frame::CiblerOuvrir { exclue, .. } => self
                .figs
                .iter()
                .filter(|f| f.id != *exclue && f.cases.iter().any(|&c| self.ferme_par(c, f.owner)))
                .map(|f| Action::Figure(f.id))
                .collect(),
            Frame::Debloquer { .. } => (0..m).filter(|&c| !self.existe[c as usize]).map(Action::Debloquer).collect(),
            Frame::Bident { p } => {
                let mut v = Vec::new();
                for c in 0..m {
                    let i = c as usize;
                    if self.existe[i] && self.resa[i] == 0 && self.pts[i] == AUCUN {
                        v.push(Action::Reserver(c));
                    }
                }
                for c in 0..m {
                    let i = c as usize;
                    if self.pts[i] != AUCUN && self.pts[i] != NEUTRE && !self.boucliers[i] {
                        v.push(Action::Bouclier(c));
                    }
                }
                let _ = p;
                v.push(Action::Stop);
                v
            }
            Frame::CiblerFig { .. } => self.figs.iter().map(|f| Action::Figure(f.id)).collect(),
            Frame::Reaction { .. } => vec![Action::Utiliser, Action::Garder],
            _ => vec![],
        }
    }

    // ---------------------------------------------------------------- croissance du plateau (v2)
    /// Existe-t-il une fenêtre 4x4 dont aucune case du contour n'est réservée par un adversaire de p ?
    fn fenetre_possible(&self, p: u8) -> bool {
        let autres = !(1u8 << p);
        for r0 in 0..=(self.rows - 4).max(-1) {
            for c0 in 0..=(self.cols - 4).max(-1) {
                let mut ok = true;
                'v: for i in 0..4 {
                    for k in 0..4 {
                        if (i == 0 || i == 3 || k == 0 || k == 3)
                            && (self.resa[self.cell(r0 + i, c0 + k) as usize] & autres != 0 || !self.existe_en(r0 + i, c0 + k))
                        {
                            ok = false;
                            break 'v;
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
    /// Quand les réservations empêchent un joueur de former le moindre carré, on ajoute une ligne
    /// en haut et en bas, une colonne à gauche et à droite, jusqu'à ce qu'un carré ait la place.
    fn croissance(&mut self) {
        let mut garde = 0;
        while garde < 20 && self.rows < 80 && self.cols < 80 && !(0..self.n as u8).all(|p| self.fenetre_possible(p)) {
            self.grandir();
            garde += 1;
        }
    }
    pub fn grandir(&mut self) {
        let avant = self.existe.clone();
        let (r0, c0) = (self.rows, self.cols);
        self.recadrer(1, 1, r0 + 2, c0 + 2);
        // une case apparaît tout autour de celles qui existaient (sur un plateau rectangulaire : un anneau complet)
        for r in 0..self.rows {
            for k in 0..self.cols {
                let voisine = (-1..=1).any(|a| {
                    (-1..=1).any(|b| {
                        let (x, y) = (r - 1 + a, k - 1 + b);
                        x >= 0 && x < r0 && y >= 0 && y < c0 && avant[(x * c0 + y) as usize]
                    })
                });
                if voisine {
                    let i = self.cell(r, k) as usize;
                    self.existe[i] = true;
                }
            }
        }
    }
    /// Change le cadre de la grille : l'ancienne case (r,c) devient (r+dr, c+dc). Les cases ajoutées
    /// n'existent pas encore ; les cases retirées doivent être vides.
    fn recadrer(&mut self, dr: i32, dc: i32, r1: i32, c1: i32) {
        let (r0, c0) = (self.rows, self.cols);
        let m1 = (r1 * c1) as usize;
        let nv = |c: Cell| -> Cell {
            let (r, k) = (c as i32 / c0, c as i32 % c0);
            ((r + dr) * c1 + k + dc) as Cell
        };
        let remap_ = |f: &mut dyn FnMut(usize, usize)| {
            for r in 0..r0 {
                for k in 0..c0 {
                    let (x, y) = (r + dr, k + dc);
                    if x >= 0 && x < r1 && y >= 0 && y < c1 {
                        f((r * c0 + k) as usize, (x * c1 + y) as usize);
                    }
                }
            }
        };
        macro_rules! remap {
            ($champ:ident, $vide:expr) => {{
                let vieux = std::mem::replace(&mut self.$champ, vec![$vide; m1]);
                let neuf = &mut self.$champ;
                remap_(&mut |a, b| neuf[b] = vieux[a]);
            }};
        }
        remap!(existe, false);
        remap!(pts, AUCUN);
        remap!(fermes, 0);
        remap!(resa, 0);
        remap!(resa_ligne, 0);
        remap!(boucliers, false);
        remap!(interdits, false);
        remap!(naissance, 0);
        self.creux = vec![0; m1];
        for f in self.figs.iter_mut() {
            for c in f.cases.iter_mut().chain(f.creux.iter_mut()) {
                *c = nv(*c);
            }
        }
        for f in self.pile.iter_mut() {
            match f {
                Frame::Detruire { fixe: Some(c), .. } => *c = nv(*c),
                Frame::Reaction { effet, .. } => {
                    *effet = match *effet {
                        Effet::Detruire(c) => Effet::Detruire(nv(c)),
                        Effet::Ouvrir(c, p) => Effet::Ouvrir(nv(c), p),
                    }
                }
                Frame::PoserA { c, .. } => *c = nv(*c),
                Frame::Disloc { c, .. } => *c = nv(*c),
                Frame::Rase { restant, .. } | Frame::OuvrirFig { restant, .. } | Frame::OuvrirBord { restant, .. } => {
                    for c in restant.iter_mut() {
                        *c = nv(*c);
                    }
                }
                _ => {}
            }
        }
        self.rows = r1;
        self.cols = c1;
        self.origine = (self.origine.0 + dr, self.origine.1 + dc);
        self.recalc_creux();
    }
    /// Fait apparaître les cases grisées autour du plateau (déblocage).
    fn ouvrir_marge(&mut self) {
        let m = MARGE_DEBLOCAGE.min((90 - self.rows.max(self.cols)) / 2).max(0);
        self.recadrer(m, m, self.rows + 2 * m, self.cols + 2 * m);
    }
    /// Retire les lignes et colonnes du pourtour qui ne contiennent aucune case du plateau.
    fn rogner(&mut self) {
        let ex: Vec<(i32, i32)> = (0..self.nb_cases()).filter(|&i| self.existe[i]).map(|i| self.rc(i as Cell)).collect();
        let (r0, r1) = (ex.iter().map(|x| x.0).min().unwrap(), ex.iter().map(|x| x.0).max().unwrap());
        let (c0, c1) = (ex.iter().map(|x| x.1).min().unwrap(), ex.iter().map(|x| x.1).max().unwrap());
        self.recadrer(-r0, -c0, r1 - r0 + 1, c1 - c0 + 1);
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
        self.appliquer_brut(a);
        if self.regles.v2 && matches!(a, Action::Reserver(_)) {
            self.croissance();
        }
    }

    fn appliquer_brut(&mut self, a: &Action) {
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
                    if mode == Mode::Restitue {
                        self.restes.clear();
                        self.deplace = false;
                    }
                } else if let Frame::Poser { n, .. } = &mut self.pile[top] {
                    *n = n2;
                }
                if mode != Mode::Restitue {
                    self.declencher_bident(p);
                }
            }
            Frame::Disloc { c, pl, .. } => {
                self.pop();
                let disloquer = matches!(a, Action::Disloquer);
                if let Some(Frame::OuvrirFig { garder, .. }) = self.pile.last_mut() {
                    *garder = Some(!disloquer);
                }
                self.resoudre_disloc(c, pl, disloquer);
            }
            Frame::CiblerOuvrir { p, .. } => {
                self.pop();
                if let Action::Figure(id) = a {
                    if let Some(f) = self.figs.iter().find(|f| f.id == *id) {
                        let (pl, restant) = (f.owner, f.cases.clone());
                        self.pile.push(Frame::OuvrirFig { p, pl, restant, garder: None });
                    }
                }
            }
            Frame::Debloquer { p, n } => {
                if let Action::Debloquer(c) = a {
                    self.existe[*c as usize] = true;
                    self.resa[*c as usize] |= 1 << p;
                    if self.regles.v4 {
                        self.resa_ligne[*c as usize] |= 1 << p; // réservation définitive
                    }
                }
                if n <= 1 {
                    self.pop();
                    self.rogner();
                } else if let Frame::Debloquer { n, .. } = &mut self.pile[top] {
                    *n -= 1;
                }
            }
            Frame::Bident { p } => {
                self.pop();
                match a {
                    Action::Bouclier(c) => self.boucliers[*c as usize] = true,
                    Action::Reserver(c) => self.resa[*c as usize] |= 1 << p,
                    _ => {}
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
                    let cnt2 = cnt + 1;
                    if cnt2 >= mx {
                        self.pop();
                        self.fin_ouvrir_propres(p, cnt2);
                    } else if let Frame::OuvrirPropres { cnt, .. } = &mut self.pile[top] {
                        *cnt = cnt2;
                    }
                    self.ouvrir_point(p, *c, *pl);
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
                    if !self.regles.v2 {
                        self.interdits[*c as usize] = true;
                    }
                    self.demander(p, Effet::Ouvrir(*c, *pl), Apres::Rien);
                }
            }
            Frame::Sacrifier { n, p } => {
                if let Action::Sacrifier(c) = a {
                    if self.deplace {
                        let i = *c as usize;
                        self.restes.push((self.ferme_par(*c, p), self.boucliers[i]));
                    }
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
        if self.regles.v2 && self.croix_adverse(p) {
            // la croix de l'adversaire rend neutres les points que l'on place
            self.pts[i] = NEUTRE;
            self.naissance[i] = self.tour_n;
        }
        match mode {
            Mode::Restitue => {
                if !self.restes.is_empty() {
                    let (ferme, bouclier) = self.restes.remove(0);
                    if ferme {
                        self.fermes[i] |= 1 << p;
                    }
                    self.boucliers[i] = bouclier;
                }
            }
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

    fn declencher_bident(&mut self, p: u8) {
        if self.figs.iter().any(|f| f.owner == p && f.nom == BIDENT) {
            self.pile.push(Frame::Bident { p });
        }
    }

    pub fn croix_adverse(&self, p: u8) -> bool {
        self.figs.iter().any(|f| f.nom == CROIX && f.owner != p)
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
            Effet::Ouvrir(c, pl) => self.ouvrir_point(source, c, pl),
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
        if nom == ANGLE || (nom == BORD && self.regles.v4) || nom == OUVERTURE || nom == SACRIFICE5 || nom == OUVERTURE_FIG || (self.regles.v2 && nom == TROIS_POINTS) {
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
                let k = if self.regles.v2 { nb + 3 } else { nb - if self.regles.resa_compte_elle_meme { 0 } else { 1 } };
                self.pile.push(Frame::Reserver { p, n: k, ligne: false });
            }
            OUVERTURE => self.pile.push(Frame::OuvrirPropres { p, mx: 3, cnt: 0 }),
            REMPLACEMENT => self.pile.push(Frame::Detruire { p, n: 1, fixe: None, apres: Apres::Remplacer }),
            SACRIFICE5 => {
                let mode = if self.regles.v2 { Mode::Restitue } else { Mode::Extra };
                if self.regles.v2 {
                    self.deplace = true;
                    self.restes.clear();
                }
                self.pile.push(Frame::Poser { p, n: 5, mode });
                self.pile.push(Frame::Sacrifier { p, n: 5 });
            }
            BORD if self.regles.v4 => {
                // v4 : ouvre ses propres points fermés du bord, sauf ceux de la figure
                let restant = (0..self.nb_cases() as Cell).filter(|&c| self.sur_bord(c) && self.ferme_par(c, p) && !cases.contains(&c)).collect();
                self.pile.push(Frame::OuvrirBord { p, restant });
            }
            BORD if self.regles.v2 => {
                // v2 : ouvre les points fermés des adversaires situés sur un bord (jamais les siens)
                for c in 0..self.nb_cases() as Cell {
                    if !self.sur_bord(c) || self.ferme_par(c, p) {
                        continue;
                    }
                    let o = self.pts[c as usize];
                    for a in 0..self.n as u8 {
                        if a != p && self.ferme_par(c, a) && (o == a as i8 || o == NEUTRE) {
                            self.demander(p, Effet::Ouvrir(c, a), Apres::Rien);
                        }
                    }
                }
            }
            BORD => {
                for c in 0..self.nb_cases() as Cell {
                    let o = self.pts[c as usize];
                    if self.ferme_par(c, p) && (o == p as i8 || o == NEUTRE) && self.sur_bord(c) {
                        self.ouvrir_point(p, c, p);
                    }
                }
            }
            DIAGONALE => {
                self.pile.push(Frame::Debloquer { p, n: if self.regles.v4 { 3 } else { 2 } * cases.len() as i32 });
                self.ouvrir_marge();
            }
            OUVERTURE_FIG => self.pile.push(Frame::CiblerOuvrir { p, exclue: self.nid - 1 }),
            LIGNE => self.pile.push(Frame::Reserver { p, n: 2 * cases.len() as i32, ligne: true }),
            DESTRUCTION_O => self.pile.push(Frame::Detruire { p, n: 1, fixe: cible, apres: Apres::Rien }),
            SACRIFICE_OUV => {
                self.pile.push(Frame::OuvrirN { p, n: 3 });
                self.pile.push(Frame::Sacrifier { p, n: 2 });
            }
            SPIRALE if self.regles.v2 => {
                let k = cases.len() as i32;
                self.dec[p as usize] += 5 * k;
                self.pile.push(Frame::Reserver { p, n: k, ligne: false });
                self.pile.push(Frame::Bouclier { p, n: 3 * k });
            }
            SPIRALE => {
                self.dec[p as usize] += 3 * cases.len() as i32;
                self.pile.push(Frame::Bouclier { p, n: 3 * cases.len() as i32 });
            }
            BOUCLIER => self.pile.push(Frame::CiblerFig { p }),
            RASE if self.regles.v4 => {
                // v4 : tous les points fermés disparaissent d'un coup (les siens et les neutres compris),
                // sauf ceux de la figure et ceux qui portent un bouclier (le bouclier n'est pas consommé).
                let rases: Vec<Cell> = (0..self.nb_cases() as Cell)
                    .filter(|&c| {
                        let i = c as usize;
                        self.fermes[i] != 0 && !cases.contains(&c) && (self.pts[i] == NEUTRE || !self.boucliers[i])
                    })
                    .collect();
                for c in rases {
                    self.detruire_point(c);
                }
            }
            RASE => {
                let v2 = self.regles.v2;
                let restant: Vec<Cell> = (0..self.nb_cases() as Cell)
                    .filter(|&c| self.fermes[c as usize] != 0 && !(v2 && self.pts[c as usize] == p as i8))
                    .collect();
                self.pile.push(Frame::Rase { p, restant });
            }
            TROIS_POINTS => self.pile.push(Frame::Poser { p, n: if self.regles.v2 { 4 } else { 3 }, mode: Mode::ExtraClose }),
            CHEVRON => self.pile.push(Frame::Poser { p, n: 3, mode: Mode::ExtraClose }),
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
                        if self.regles.v2 && self.croix_adverse(p) {
                            self.pts[c as usize] = NEUTRE;
                            self.naissance[c as usize] = self.tour_n;
                        }
                        if self.regles.v3 {
                            // le remplaçant arrive protégé, sur une case réservée pour toujours
                            self.boucliers[c as usize] = self.pts[c as usize] != NEUTRE;
                            self.resa[c as usize] |= 1 << p;
                            self.resa_ligne[c as usize] |= 1 << p;
                            self.croissance();
                        }
                        self.declencher_bident(p);
                    }
                    continue;
                }
                Frame::OuvrirFig { p, pl, restant, .. } => {
                    if restant.is_empty() {
                        self.pop();
                        continue;
                    }
                    let c = restant[0];
                    if let Frame::OuvrirFig { restant, .. } = &mut self.pile[top] {
                        restant.remove(0);
                    }
                    if self.pts[c as usize] != AUCUN && self.ferme_par(c, pl) {
                        self.demander(p, Effet::Ouvrir(c, pl), Apres::Rien);
                    }
                    continue;
                }
                Frame::OuvrirBord { p, restant } => {
                    if restant.is_empty() {
                        self.pop();
                        continue;
                    }
                    let c = restant[0];
                    if let Frame::OuvrirBord { restant, .. } = &mut self.pile[top] {
                        restant.remove(0);
                    }
                    self.ouvrir_point(p, c, p);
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
                    if self.pts[c as usize] != AUCUN && self.fermes[c as usize] != 0 && !(self.regles.v2 && self.pts[c as usize] == p as i8) {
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
                if matches!(f, Frame::Debloquer { .. }) {
                    self.rogner();
                }
                if let Frame::Poser { n, mode, .. } = f {
                    if mode == Mode::Restitue {
                        self.restes.clear();
                        self.deplace = false;
                    } else if n > 0 {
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
        if self.regles.v2 && !self.regles.v3 && !self.saute_echeance && self.figs.iter().any(|f| f.owner == p && f.nom == ASCENSION) {
            self.niveaux[p as usize] += 1;
        }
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
            Action::Disloquer => "disloquer".into(),
            Action::Pointille => "pointille".into(),
            Action::Debloquer(c) => format!("debloquer {}", rc(*c)),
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

    fn nouveau(d0: Vec<u8>, d1: Vec<u8>, taille: i32) -> Jeu {
        let mut r = Regles::default();
        r.premier_ferme = false;
        Jeu::new(vec![d0, d1], taille, taille, r, 0)
    }
    fn vers_tactique(j: &mut Jeu) -> u8 {
        let p = j.decideur().unwrap();
        j.pile = vec![Frame::Tactique(p)];
        p
    }

    #[test]
    fn plateau_grandit_quand_une_reservation_bloque_tout_carre() {
        let mut j = nouveau(vec![LIGNE, ANGLE, ZIGZAG, NIVEAU, RESA_FIG], vec![LIGNE, ANGLE, ZIGZAG, NIVEAU, RESA_FIG], 8);
        // le joueur 1 réserve toutes les cases des lignes paires : aucune fenêtre 4x4 n'est libre pour le joueur 0
        for r in (0..8).step_by(2) {
            for c in 0..8 {
                let i = j.cell(r, c) as usize;
                j.resa[i] |= 2;
            }
        }
        assert!(!j.fenetre_possible(0));
        j.pile = vec![Frame::Tactique(1), Frame::Reserver { p: 1, n: 1, ligne: false }];
        let libre = (0..j.nb_cases() as Cell).find(|&c| j.resa[c as usize] == 0 && j.pts[c as usize] == AUCUN).unwrap();
        let avant = j.cell(2, 3);
        j.jouer(&Action::Reserver(libre));
        assert_eq!(j.rows, 14);
        assert_eq!(j.cols, 14);
        assert!(j.fenetre_possible(0));
        assert_eq!(j.resa[j.cell(2 + 3, 3 + 3) as usize] & 2, 2, "les réservations suivent leur case");
        let _ = avant;
        assert_eq!(j.pts.len(), 196);
    }

    #[test]
    fn la_ligne_rend_irreversible_sa_propre_reservation() {
        let mut j = nouveau(vec![LIGNE, ANGLE, ZIGZAG, NIVEAU, RESA_FIG], vec![LIGNE, ANGLE, ZIGZAG, NIVEAU, RESA_FIG], 12);
        let p = j.decideur().unwrap();
        let c = j.cell(3, 3);
        j.resa[c as usize] |= 1 << p;
        j.pile = vec![Frame::Tactique(p), Frame::Reserver { p, n: 2, ligne: true }];
        assert!(j.actions_legales().contains(&Action::Reserver(c)));
        j.jouer(&Action::Reserver(c));
        assert_ne!(j.resa_ligne[c as usize] & (1 << p), 0);
        // une fois irréversible, elle n'est plus proposée
        assert!(!j.actions_legales().contains(&Action::Reserver(c)));
    }

    #[test]
    fn le_neutre_compte_pour_tous() {
        let mut j = nouveau(vec![LIGNE, ANGLE, ZIGZAG, NIVEAU, RESA_FIG], vec![LIGNE, ANGLE, ZIGZAG, NIVEAU, RESA_FIG], 12);
        for (r, c) in [(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (1, 3), (2, 0), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3)] {
            let i = j.cell(r, c) as usize;
            j.pts[i] = if (r + c) % 2 == 0 { 0 } else { NEUTRE };
        }
        assert!(j.a_carre(0));
        for p in j.pts.iter_mut() {
            if *p == 0 {
                *p = NEUTRE;
            }
        }
        assert!(j.a_carre(0) && j.a_carre(1), "un carré de neutres compte pour tous");
    }

    #[test]
    fn croix_ascension_et_neutralisation() {
        let d = vec![CROIX, ASCENSION, ANGLE, LIGNE, ZIGZAG];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vars(&mut j);
        // le joueur p possède une croix : les points posés par l'adversaire deviennent neutres
        j.creer_figure(p, CROIX, &[j.cell(5, 6), j.cell(6, 5), j.cell(6, 6), j.cell(6, 7), j.cell(7, 6)], &[]);
        for c in [j.cell(5, 6), j.cell(6, 5), j.cell(6, 6), j.cell(6, 7), j.cell(7, 6)] {
            j.pts[c as usize] = p as i8;
        }
        let q = 1 - p;
        let c = j.cell(0, 0);
        j.poser(q, c, Mode::Extra);
        assert_eq!(j.pts[c as usize], NEUTRE);
        j.poser(p, j.cell(1, 1), Mode::Extra);
        assert_eq!(j.pts[j.cell(1, 1) as usize], p as i8);
        // un premier point retiré ne disloque pas, le second oui, et les points restants s'ouvrent
        j.detruire_point(j.cell(5, 6));
        assert!(j.figs.iter().any(|f| f.nom == CROIX));
        assert!(j.ferme_par(j.cell(7, 6), p));
        j.detruire_point(j.cell(6, 5));
        assert!(!j.figs.iter().any(|f| f.nom == CROIX));
        assert!(!j.ferme_par(j.cell(7, 6), p), "tous les points restants doivent s'ouvrir");
        assert!(!j.ferme_par(j.cell(6, 6), p));
        // ascension (règles v2) : +1 niveau à chaque échéance
        j.regles = Regles::v2();
        j.creer_figure(p, ASCENSION, &[j.cell(9, 0), j.cell(9, 1)], &[]);
        let n0 = j.niveau(p);
        j.pile = vec![Frame::Echeance(p)];
        j.avancer();
        assert_eq!(j.niveau(p), n0 + 1);
    }
    fn vars(j: &mut Jeu) -> u8 {
        j.decideur().unwrap()
    }

    #[test]
    fn ouverture_au_choix_dislocation_ou_pointilles() {
        let d = vec![ANGLE, OUVERTURE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let cs = [j.cell(4, 4), j.cell(4, 5), j.cell(5, 4)];
        for &c in &cs {
            j.pts[c as usize] = p as i8;
        }
        j.creer_figure(p, ANGLE, &cs, &[]);
        j.ouvrir_point(p, cs[0], p);
        assert!(matches!(j.pile.last(), Some(Frame::Disloc { .. })));
        j.jouer(&Action::Pointille);
        assert_eq!(j.figs.len(), 1);
        assert!(j.figs[0].pointille);
        assert!(!j.ferme_par(cs[0], p));
        j.ouvrir_point(p, cs[1], p);
        j.jouer(&Action::Disloquer);
        assert!(j.figs.is_empty());
    }

    #[test]
    fn sacrifice5_deplace_les_points_tels_quels() {
        let d = vec![SACRIFICE5, ANGLE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let cs: Vec<Cell> = (0..5).map(|k| j.cell(2, k)).collect();
        for &c in &cs {
            j.pts[c as usize] = p as i8;
        }
        j.fermes[cs[0] as usize] |= 1 << p;
        j.boucliers[cs[1] as usize] = true;
        j.deplace = true;
        j.restes.clear();
        j.pile = vec![Frame::Tactique(p), Frame::Poser { p, n: 5, mode: Mode::Restitue }, Frame::Sacrifier { p, n: 5 }];
        for &c in &cs {
            j.jouer(&Action::Sacrifier(c));
        }
        assert_eq!(j.restes.len(), 5);
        let cibles: Vec<Cell> = (0..5).map(|k| j.cell(8, k)).collect();
        for &c in &cibles {
            j.jouer(&Action::Poser(c));
        }
        assert!(j.ferme_par(cibles[0], p));
        assert!(j.boucliers[cibles[1] as usize]);
        assert!(!j.ferme_par(cibles[2], p));
        assert!(!j.deplace && j.restes.is_empty());
    }

    #[test]
    fn rase_et_bord_epargnent_les_points_du_joueur() {
        let d = vec![RASE, BORD, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        j.regles.v4 = false; // comportement des règles v3
        let p = vers_tactique(&mut j);
        let q = 1 - p;
        let (a, b, c) = (j.cell(5, 5), j.cell(6, 6), j.cell(0, 3));
        j.pts[a as usize] = p as i8;
        j.fermes[a as usize] |= 1 << p;
        j.pts[b as usize] = q as i8;
        j.fermes[b as usize] |= 1 << q;
        j.pts[c as usize] = q as i8;
        j.fermes[c as usize] |= 1 << q;
        let (e, f) = (j.cell(0, 6), j.cell(11, 6));
        j.pts[e as usize] = p as i8;
        j.fermes[e as usize] |= 1 << p;
        j.pts[f as usize] = q as i8;
        j.fermes[f as usize] |= 1 << q;
        let mut j2 = j.clone();
        j.former(p, &Action::Former { nom: RASE, cases: vec![], cible: None, creux: vec![] });
        j.avancer();
        assert_eq!(j.pts[a as usize], p as i8, "le rasage épargne mes points");
        assert_eq!(j.pts[b as usize], AUCUN);
        assert_eq!(j.pts[c as usize], AUCUN);
        j2.former(p, &Action::Former { nom: BORD, cases: vec![], cible: None, creux: vec![] });
        j2.avancer();
        assert!(j2.ferme_par(e, p), "le bord n'ouvre pas mes points");
        assert!(!j2.ferme_par(c, q) && !j2.ferme_par(f, q), "le bord ouvre ceux de l'adversaire");
        assert!(j2.ferme_par(b, q), "mais pas ceux qui ne sont pas sur le bord");
    }

    #[test]
    fn dividende_supprime_et_niveaux_de_depart() {
        let d = vec![ANGLE, LIGNE, ZIGZAG, NIVEAU, RESA_FIG];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        j.definir_niveaux(vec![3, 0]);
        assert_eq!(j.dec[0], 13);
        let mut k = nouveau(d.clone(), d.clone(), 12);
        let p = k.decideur().unwrap();
        for c in 0..4 {
            let i = k.cell(0, c) as usize;
            k.pts[i] = p as i8;
        }
        k.debut_tour(p);
        assert_eq!(k.dec[p as usize], 20, "10 de départ + 10 du tour, sans dividende pour les points ouverts");
    }

    #[test]
    fn nouvelles_formes() {
        let mut j = nouveau(vec![BOUCLIER, CHEVRON, TROIS_POINTS, LIGNE, ZIGZAG], vec![ANGLE; 1].into_iter().chain([LIGNE, ZIGZAG, NIVEAU, RESA_FIG]).collect(), 12);
        let p = vers_tactique(&mut j);
        let (a, b) = (j.cell(2, 2), j.cell(5, 5));
        for &c in &[a, b] {
            j.pts[c as usize] = p as i8;
        }
        let acts = j.formations(p);
        assert!(acts.iter().any(|x| matches!(x, Action::Former { nom, cases, creux, .. } if *nom == BOUCLIER && cases.len() == 2 && creux.len() == 2)));
        let ch = [j.cell(4, 3), j.cell(5, 4), j.cell(6, 3)];
        for &c in &ch {
            j.pts[c as usize] = p as i8;
        }
        let acts = j.formations(p);
        assert!(acts.iter().any(|x| matches!(x, Action::Former { nom, cases, .. } if *nom == CHEVRON && cases.len() == 3)));
    }

    fn placer(j: &mut Jeu, p: u8, l: &[(i32, i32)]) -> Vec<Cell> {
        let v: Vec<Cell> = l.iter().map(|&(r, k)| j.cell(r, k)).collect();
        for &c in &v {
            j.pts[c as usize] = p as i8;
        }
        v
    }
    fn trouver_forme(j: &Jeu, p: u8, nom: u8, cases: &[Cell]) -> Option<Action> {
        let mut t = cases.to_vec();
        t.sort();
        j.formations(p).into_iter().find(|a| matches!(a, Action::Former { nom: n, cases: c, .. } if *n == nom && { let mut c = c.clone(); c.sort(); c == t }))
    }

    #[test]
    fn v3_toutes_les_formes_ont_leur_miroir() {
        let cle = |pts: Vec<(i32, i32)>, cr: Vec<(i32, i32)>, ci: Option<(i32, i32)>| {
            let tous: Vec<_> = pts.iter().chain(cr.iter()).chain(ci.iter()).cloned().collect();
            let (r, k) = (tous.iter().map(|x| x.0).min().unwrap(), tous.iter().map(|x| x.1).min().unwrap());
            let n = |v: Vec<(i32, i32)>| { let mut v: Vec<_> = v.into_iter().map(|x| (x.0 - r, x.1 - k)).collect(); v.sort(); v };
            (n(pts), n(cr), ci.map(|x| (x.0 - r, x.1 - k)))
        };
        for nom in 0..NB_NOMS {
            let g = gab(nom, 3);
            let cles: Vec<_> = g.iter().map(|g| cle(g.pts.to_vec(), g.creux.to_vec(), g.cible)).collect();
            for x in g {
                let m = |v: &[(i32, i32)]| v.iter().map(|&(r, k)| (r, -k)).collect::<Vec<_>>();
                assert!(cles.contains(&cle(m(x.pts), m(x.creux), x.cible.map(|(r, k)| (r, -k)))), "miroir manquant : figure {}", nom);
            }
        }
        assert_eq!(gab(SACRIFICE5 as usize, 2).len(), 4);
        assert_eq!(gab(SACRIFICE5 as usize, 3).len(), 8);
    }

    #[test]
    fn v3_diagonale_debloque_et_reserve_hors_plateau() {
        let d = vec![DIAGONALE, ANGLE, LIGNE, ZIGZAG, RESA_FIG];
        let mut j = nouveau(d.clone(), d.clone(), 8);
        j.regles.v4 = false;
        let p = vers_tactique(&mut j);
        let cs = placer(&mut j, p, &[(2, 2), (3, 3), (4, 4)]);
        let a = trouver_forme(&j, p, DIAGONALE, &cs).expect("diagonale");
        j.jouer(&a);
        assert_eq!((j.rows, j.cols), (18, 18));
        let acts = j.actions_legales();
        assert_eq!(acts.len(), 18 * 18 - 64, "toutes les cases grisées, et rien d'autre");
        // on débloque 6 cases au-dessus du plateau (ancienne case (0,0) = (5,5))
        for (r, k) in [(4, 5), (4, 6), (4, 7), (4, 8), (3, 5), (3, 8)] {
            let c = j.cell(r, k);
            assert!(j.actions_legales().contains(&Action::Debloquer(c)));
            j.jouer(&Action::Debloquer(c));
        }
        assert_eq!((j.rows, j.cols), (10, 8), "les bandes vides disparaissent");
        assert_eq!(j.origine, (2, 0));
        assert_eq!(j.existe.iter().filter(|x| **x).count(), 64 + 6);
        let (neuve, absente) = (j.cell(1, 0), j.cell(0, 1));
        assert_eq!(j.resa[neuve as usize], 1 << p);
        assert!(j.peut_poser(p, neuve, false) && !j.peut_poser(1 - p, neuve, false));
        assert!(!j.peut_poser(p, absente, false));
        assert_eq!(j.pts[j.cell(4, 2) as usize], p as i8, "les points suivent leur case");
        assert!(j.figs[0].cases.contains(&j.cell(5, 3)));
    }

    #[test]
    fn v3_ouverture_ciblee() {
        let d = vec![OUVERTURE_FIG, ANGLE, LIGNE, ZIGZAG, NIVEAU];
        for garder in [true, false] {
            let mut j = nouveau(d.clone(), d.clone(), 12);
            let p = vers_tactique(&mut j);
            let q = 1 - p;
            let adv = placer(&mut j, q, &[(8, 8), (8, 9), (9, 8)]);
            j.creer_figure(q, ANGLE, &adv, &[]);
            let cs = placer(&mut j, p, &[(4, 2), (2, 2), (2, 4)]);
            let a = trouver_forme(&j, p, OUVERTURE_FIG, &cs).expect("ouverture ciblée");
            assert!(matches!(&a, Action::Former { creux, .. } if creux.len() == 2));
            j.jouer(&a); // une seule figure à cibler : choix automatique, puis une seule question
            assert!(matches!(j.pile.last(), Some(Frame::Disloc { .. })));
            j.jouer(if garder { &Action::Pointille } else { &Action::Disloquer });
            assert!(adv.iter().all(|&c| j.ouvert(q, c)), "tous les points sont ouverts");
            assert!(!matches!(j.pile.last(), Some(Frame::Disloc { .. })), "la question n'est posée qu'une fois");
            assert_eq!(j.nb_figures(q), garder as i32);
        }
    }

    #[test]
    fn v3_bident_recompense_chaque_point() {
        let d = vec![BIDENT, ANGLE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let cs = placer(&mut j, p, &[(2, 2), (4, 3), (2, 4)]);
        let a = trouver_forme(&j, p, BIDENT, &cs).expect("bident");
        j.jouer(&a);
        j.pile = vec![Frame::Tactique(p), Frame::Poser { p, n: 2, mode: Mode::Extra }];
        j.jouer(&Action::Poser(j.cell(8, 8)));
        assert!(matches!(j.pile.last(), Some(Frame::Bident { .. })));
        j.jouer(&Action::Bouclier(j.cell(8, 8)));
        assert!(j.boucliers[j.cell(8, 8) as usize]);
        j.jouer(&Action::Poser(j.cell(9, 9)));
        j.jouer(&Action::Reserver(j.cell(0, 0)));
        assert_eq!(j.resa[0], 1 << p);
        assert!(!matches!(j.pile.last(), Some(Frame::Bident { .. })));
    }

    #[test]
    fn v3_ascension_paie_les_points_ouverts() {
        let d = vec![ASCENSION, ANGLE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = j.decideur().unwrap();
        let cs = placer(&mut j, p, &[(0, 0), (0, 1)]);
        j.creer_figure(p, ASCENSION, &cs, &[]);
        placer(&mut j, p, &[(5, 5), (7, 7), (9, 9)]);
        let i = j.cell(3, 3) as usize;
        j.pts[i] = NEUTRE;
        j.dec[p as usize] = 0;
        j.debut_tour(p);
        assert_eq!(j.dec[p as usize], 10 + 6, "+2 par point ouvert, sans compter le neutre");
        let n = j.niveau(p);
        j.pile = vec![Frame::Echeance(p)];
        j.avancer();
        assert_eq!(j.niveau(p), n, "le niveau ne monte plus");
    }

    #[test]
    fn v3_remplacement_protege_et_reserve() {
        let d = vec![REMPLACEMENT, DESTRUCTION2, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let cs = placer(&mut j, p, &[(3, 1), (3, 0), (2, 1), (3, 2)]); // losange : ancienne forme de la double destruction
        let x = placer(&mut j, 1 - p, &[(8, 8)])[0];
        let a = trouver_forme(&j, p, REMPLACEMENT, &cs).expect("nouvelle forme du remplacement");
        assert!(trouver_forme(&j, p, DESTRUCTION2, &cs).is_none());
        j.jouer(&a);
        j.jouer(&Action::Cibler(x));
        assert_eq!(j.pts[x as usize], p as i8);
        assert!(j.boucliers[x as usize]);
        assert_eq!((j.resa[x as usize], j.resa_ligne[x as usize]), (1 << p, 1 << p));
    }

    #[test]
    fn v3_neutre_utilisable_tout_de_suite() {
        let d = vec![NEUTRE_FIG, ANGLE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        placer(&mut j, p, &[(5, 5), (5, 6)]);
        let c = j.cell(6, 5);
        j.pts[c as usize] = NEUTRE;
        j.naissance[c as usize] = j.tour_n;
        assert!(j.formations(p).iter().any(|a| matches!(a, Action::Former { nom, cases, .. } if *nom == ANGLE && cases.contains(&c))));
        let a = trouver_forme(&j, p, NEUTRE_FIG, &[c]).expect("figure du neutre avec un point neutre");
        j.jouer(&a);
        assert!(j.ferme_par(c, p));
        j.jouer(&Action::Poser(j.cell(0, 0)));
        assert!(!j.formations(p).iter().any(|a| matches!(a, Action::Former { nom, .. } if *nom == NEUTRE_FIG)), "une fois par tour");
    }

    #[test]
    fn v3_un_point_rouvert_appartient_a_deux_figures() {
        let d = vec![ANGLE, OUVERTURE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let cs = placer(&mut j, p, &[(4, 4), (4, 5), (5, 4)]);
        j.creer_figure(p, ANGLE, &cs, &[]);
        j.ouvrir_point(p, cs[0], p);
        j.jouer(&Action::Pointille);
        let l = [cs[0], j.cell(3, 4), j.cell(2, 4)];
        placer(&mut j, p, &[(3, 4), (2, 4)]);
        j.creer_figure(p, LIGNE, &l, &[]);
        assert_eq!(j.nb_figures(p), 2);
        assert!(j.figs[0].pointille && !j.figs[1].pointille);
        assert_eq!(j.figs.iter().filter(|f| f.cases.contains(&cs[0])).count(), 2);
        j.detruire_point(cs[0]);
        assert_eq!(j.nb_figures(p), 0, "détruire le point commun disloque les deux");
    }

    #[test]
    fn v3_dislocation_automatique_si_le_choix_est_inutile() {
        let d = vec![ANGLE, OUVERTURE, LIGNE, CROIX, CHEVRON];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let cs = placer(&mut j, p, &[(4, 4), (4, 5), (5, 4)]);
        j.creer_figure(p, ANGLE, &cs, &[]);
        j.ouvrir_point(p, cs[0], p);
        assert!(!matches!(j.pile.last(), Some(Frame::Disloc { .. })));
        assert!(j.figs.is_empty());
        // une figure permanente garde le choix : la disloquer lui ferait perdre son effet
        let cr = placer(&mut j, p, &[(8, 7), (7, 8), (8, 8), (8, 9), (9, 8)]);
        j.creer_figure(p, CROIX, &cr, &[]);
        j.ouvrir_point(p, cr[0], p);
        assert!(matches!(j.pile.last(), Some(Frame::Disloc { .. })));
    }

    #[test]
    fn v4_zigzag_plusieurs_fois_par_partie() {
        let d = vec![ZIGZAG, ANGLE, LIGNE, RESA_FIG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        for k in 0..2 {
            let b = 4 * k;
            j.pile = vec![Frame::Echeance(p), Frame::Tactique(p)];
            j.joueur = p;
            let cs = placer(&mut j, p, &[(b + 1, 0), (b, 1), (b + 1, 2), (b, 3)]);
            let a = trouver_forme(&j, p, ZIGZAG, &cs).expect("zigzag encore possible");
            j.jouer(&a);
        }
        assert_eq!(j.figs.iter().filter(|f| f.nom == ZIGZAG).count(), 2);
    }

    #[test]
    fn v4_rasage_de_cinq_points_epargne_sa_figure_et_les_boucliers() {
        let d = vec![RASE, ANGLE, LIGNE, ZIGZAG, NIVEAU];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        assert!(gab(RASE as usize, 4).iter().all(|g| g.pts.len() == 5) && gab(RASE as usize, 4).len() == 8);
        let p = vers_tactique(&mut j);
        let q = 1 - p;
        let cs = placer(&mut j, p, &[(2, 2), (2, 3), (3, 4), (4, 4), (5, 3)]);
        let miens = placer(&mut j, p, &[(8, 8), (8, 10)]);
        let siens = placer(&mut j, q, &[(9, 1), (9, 3), (9, 5)]);
        for &c in &miens {
            j.fermes[c as usize] = 1 << p;
        }
        for &c in &siens[..2] {
            j.fermes[c as usize] = 1 << q;
        }
        j.boucliers[siens[1] as usize] = true;
        j.boucliers[miens[1] as usize] = true;
        let (n1, n2) = (j.cell(0, 8) as usize, j.cell(0, 10) as usize);
        j.pts[n1] = NEUTRE;
        j.pts[n2] = NEUTRE;
        j.fermes[n1] = 1 << q;
        j.resa[siens[0] as usize] = 1 << q;
        let a = trouver_forme(&j, p, RASE, &cs).expect("rasage à cinq points");
        j.jouer(&a);
        assert!(cs.iter().all(|&c| j.pts[c as usize] == p as i8), "les points de la figure sont sauvés");
        assert_eq!(j.pts[miens[0] as usize], AUCUN, "mes autres points fermés sont rasés");
        assert_eq!(j.pts[siens[0] as usize], AUCUN);
        assert_eq!(j.resa[siens[0] as usize], 1 << q, "la réservation reste");
        assert!(j.pts[siens[1] as usize] == q as i8 && j.boucliers[siens[1] as usize], "protégé, et le bouclier reste");
        assert!(j.pts[miens[1] as usize] == p as i8);
        assert_eq!(j.pts[siens[2] as usize], q as i8, "un point ouvert n'est pas rasé");
        assert_eq!((j.pts[n1], j.pts[n2]), (AUCUN, NEUTRE));
    }

    #[test]
    fn v4_bord_ouvre_mes_points_sauf_ceux_de_la_figure() {
        let d = vec![BORD, ANGLE, LIGNE, NIVEAU, CHEVRON];
        let mut j = nouveau(d.clone(), d.clone(), 12);
        let p = vers_tactique(&mut j);
        let q = 1 - p;
        let l = placer(&mut j, p, &[(11, 2), (11, 3), (11, 4)]);
        j.creer_figure(p, LIGNE, &l, &[]);
        let dedans = placer(&mut j, p, &[(6, 6)])[0];
        j.fermes[dedans as usize] = 1 << p;
        let adv = placer(&mut j, q, &[(11, 8)])[0];
        j.fermes[adv as usize] = 1 << q;
        let cs = placer(&mut j, p, &[(0, 3), (0, 4), (0, 6), (0, 7)]);
        j.pile = vec![Frame::Echeance(p), Frame::Tactique(p)];
        let a = trouver_forme(&j, p, BORD, &cs).expect("bord");
        j.jouer(&a);
        assert!(matches!(j.pile.last(), Some(Frame::Disloc { .. })));
        j.jouer(&Action::Pointille); // une seule question pour toute la ligne
        assert!(matches!(j.pile.last(), Some(Frame::Tactique(_))));
        assert!(l.iter().all(|&c| j.ouvert(p, c)) && j.figs[0].pointille);
        assert!(cs.iter().all(|&c| j.ferme_par(c, p)), "les points de la figure restent fermés");
        assert!(j.ferme_par(adv, q) && j.ferme_par(dedans, p));
        assert!(!j.disponible(p, BORD), "une fois par tour");
    }

    #[test]
    fn v4_diagonale_trois_fois_et_definitive() {
        let d = vec![DIAGONALE, ANGLE, LIGNE, ZIGZAG, RESA_FIG];
        let mut j = nouveau(d.clone(), d.clone(), 8);
        let p = vers_tactique(&mut j);
        let cs = placer(&mut j, p, &[(2, 2), (3, 3), (4, 4)]);
        let a = trouver_forme(&j, p, DIAGONALE, &cs).unwrap();
        j.jouer(&a);
        for _ in 0..9 {
            let a = j.actions_legales()[0].clone();
            assert!(matches!(a, Action::Debloquer(_)));
            j.jouer(&a);
        }
        assert_eq!(j.existe.iter().filter(|x| **x).count(), 64 + 9);
        assert_eq!(j.resa_ligne.iter().filter(|x| **x == 1 << p).count(), 9);
    }

    #[test]
    fn parties_aleatoires_toutes_figures() {
        let mut graine: u64 = 88172645463325252;
        let mut suivant = move || {
            graine ^= graine << 13;
            graine ^= graine >> 7;
            graine ^= graine << 17;
            graine
        };
        let mut finies = 0;
        for g in 0..120 {
            let mut decks = vec![];
            for _ in 0..2 {
                let mut tous: Vec<u8> = (0..NB_NOMS as u8).collect();
                for i in (1..tous.len()).rev() {
                    let k = (suivant() % (i as u64 + 1)) as usize;
                    tous.swap(i, k);
                }
                tous.truncate(if g % 3 == 0 { NB_NOMS } else { 5 + (g % 6) });
                decks.push(tous);
            }
            let mut r = Regles::default();
            r.tours_max = Some(40);
            let mut j = Jeu::new(decks, 8 + (g % 3) as i32, 8 + (g % 4) as i32, r, (g % 2) as u8);
            let mut pas = 0;
            while !j.fini() && pas < 20000 {
                let acts = j.actions_legales();
                assert!(!acts.is_empty(), "aucune action légale alors que la partie continue : {:?}", j.pile.last());
                let a = acts[(suivant() % acts.len() as u64) as usize].clone();
                j.jouer(&a);
                pas += 1;
                assert_eq!(j.pts.len(), j.nb_cases());
                assert_eq!(j.resa.len(), j.nb_cases());
                assert_eq!(j.existe.len(), j.nb_cases());
                assert!((0..j.nb_cases()).all(|i| j.existe[i] || (j.pts[i] == AUCUN && j.resa[i] == 0 && j.creux[i] == 0)), "rien hors du plateau");
                for f in &j.figs {
                    assert!(f.cases.iter().all(|&c| (c as usize) < j.nb_cases()));
                }
            }
            if j.fini() {
                finies += 1;
            }
        }
        assert!(finies >= 100, "trop de parties inachevées : {}", finies);
    }
}
