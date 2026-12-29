//! Bot du Jeu de la Perm (port Rust de bot3.py) avec évaluation linéaire apprenable.
//!
//! valeur(état) = poids · caractéristiques(état)   (du point de vue d'un joueur)
//! Les poids de départ reproduisent l'évaluation écrite à la main ; ils peuvent être
//! réajustés pour imiter les parties d'un humain (voir apprendre.rs).

use crate::jeu::*;

pub const G: f64 = 3.0; // base exponentielle des contours (proxys de pose)
pub const RESA_MOLLE: f64 = 0.35;
pub const MENACE: f64 = 1.15;
pub const K_MIN: usize = 3; // premier palier de contour compté (3..=12)
pub const NK: usize = 10;
pub const N_FIG: usize = 14; // figures « fixes » (les 14 premières)

// indices des caractéristiques
pub const F_ME: usize = 0; // NK paliers de contour pour moi
pub const F_ADV: usize = NK; // NK paliers pour l'adversaire
pub const F_DEC_ME: usize = 2 * NK;
pub const F_DEC_ADV: usize = F_DEC_ME + 1;
pub const F_OUV_ME: usize = F_DEC_ME + 2;
pub const F_OUV_ADV: usize = F_DEC_ME + 3;
pub const F_FIG_ME: usize = F_DEC_ME + 4;
pub const F_FIG_ADV: usize = F_DEC_ME + 5;
pub const F_BOU_ME: usize = F_DEC_ME + 6;
pub const F_BOU_ADV: usize = F_DEC_ME + 7;
pub const F_RES_ME: usize = F_DEC_ME + 8;
pub const F_RES_ADV: usize = F_DEC_ME + 9;
pub const F_PTS_ME: usize = F_DEC_ME + 10;
pub const F_PTS_ADV: usize = F_DEC_ME + 11;
pub const F_IMM_ADV: usize = F_DEC_ME + 12;
pub const F_IMM_ME: usize = F_DEC_ME + 13;
pub const F_ADJ_ME: usize = F_DEC_ME + 14; // paires de points voisins (8 voisins)
pub const F_ADJ_ADV: usize = F_DEC_ME + 15;
pub const F_CTR_ME: usize = F_DEC_ME + 16; // éloignement moyen du centre
pub const F_CTR_ADV: usize = F_DEC_ME + 17;
pub const F_NOM_ME: usize = F_DEC_ME + 18; // 14 figures par nom
pub const F_NOM_ADV: usize = F_NOM_ME + N_FIG;
pub const NF: usize = F_NOM_ADV + N_FIG;

pub type Feat = [f64; NF];

pub fn nom_feature(k: usize) -> String {
    const FIG: [&str; 14] = ["angle", "zigzag", "resa_fig", "niveau", "ouverture", "remplacement", "sacrifice5", "bord",
        "destruction_o", "sacrifice_ouv", "bouclier", "rase", "trois_points", "destruction2"];
    if k < NK {
        return format!("contours >= {} points (moi)", K_MIN + k);
    }
    if k < 2 * NK {
        return format!("contours >= {} points (adversaire)", K_MIN + k - NK);
    }
    let autres = ["decans moi", "decans adversaire", "points ouverts moi", "points ouverts adversaire", "figures moi",
        "figures adversaire", "boucliers moi", "boucliers adversaire", "reservations moi", "reservations adversaire",
        "points moi", "points adversaire", "menace imminente adversaire", "victoire imminente moi",
        "points voisins moi", "points voisins adversaire", "eloignement du centre moi", "eloignement du centre adversaire"];
    if k < F_NOM_ME {
        return autres[k - 2 * NK].to_string();
    }
    if k < F_NOM_ADV {
        return format!("{} moi", FIG[k - F_NOM_ME]);
    }
    format!("{} adversaire", FIG[k - F_NOM_ADV])
}

pub fn poids_defaut() -> Vec<f64> {
    let mut w = vec![0.0; NF];
    let s = 0.05;
    for i in 0..NK {
        let k = (K_MIN + i) as i32;
        let base = if i == 0 { G.powi(k) } else { G.powi(k) - G.powi(k - 1) };
        w[F_ME + i] = s * base;
        w[F_ADV + i] = -s * MENACE * base;
    }
    w[F_DEC_ME] = 0.6;
    w[F_OUV_ME] = 1.2;
    w[F_OUV_ADV] = -0.6;
    w[F_FIG_ME] = 1.5;
    w[F_FIG_ADV] = -1.5;
    w[F_BOU_ME] = 0.8;
    w[F_BOU_ADV] = -0.8;
    w[F_RES_ME] = 0.5;
    w[F_RES_ADV] = -0.5;
    w[F_PTS_ME] = 0.4;
    w[F_IMM_ADV] = -s * MENACE * G.powi(11);
    // bonus par figure (en plus du +1,5 par figure)
    let bonus = [(RESA_FIG, 1.0), (NIVEAU, 1.5), (ZIGZAG, 0.5), (BOUCLIER, 0.3)];
    for (nom, b) in bonus {
        w[F_NOM_ME + nom as usize] = b;
        w[F_NOM_ADV + nom as usize] = -b;
    }
    w
}

pub fn lire_poids(chemin: &str) -> Option<Vec<f64>> {
    let t = std::fs::read_to_string(chemin).ok()?;
    let v: Vec<f64> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() == NF {
        Some(v)
    } else {
        None
    }
}

pub fn ecrire_poids(chemin: &str, w: &[f64]) {
    let mut s = String::new();
    for (i, x) in w.iter().enumerate() {
        s.push_str(&format!("{}  # {}\n", x, nom_feature(i)));
    }
    std::fs::write(chemin, s).expect("écriture des poids impossible");
}

// ---------------------------------------------------------------- petit générateur aléatoire
#[derive(Clone)]
pub struct Alea(pub u64);
impl Alea {
    pub fn new(g: u64) -> Alea {
        Alea(g.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn melanger<T>(&mut self, v: &mut Vec<T>) {
        for i in (1..v.len()).rev() {
            let k = self.below(i + 1);
            v.swap(i, k);
        }
    }
}

// ---------------------------------------------------------------- tableaux et fenêtres
struct Tab {
    own: Vec<f64>,
    mort: Vec<bool>, // case qui bloque définitivement un contour de p
    mou: Vec<u8>,    // réservations ordinaires adverses (bloquent mollement)
}

fn tableaux(j: &Jeu, p: u8) -> Tab {
    let m = j.nb_cases();
    let mut t = Tab { own: vec![0.0; m], mort: vec![false; m], mou: vec![0; m] };
    for c in 0..m {
        let o = j.pts[c];
        if o == p as i8 {
            t.own[c] = 1.0;
        } else if o == NEUTRE {
            t.own[c] = if j.regles.v2 || j.ferme_par(c as Cell, p) { 1.0 } else { 0.5 };
        } else if o != AUCUN {
            t.mort[c] = true;
        } else {
            let autres = j.resa[c] & !(1u8 << p);
            if autres != 0 {
                if autres & j.resa_ligne[c] != 0 {
                    t.mort[c] = true;
                } else {
                    t.mou[c] += autres.count_ones() as u8;
                }
            }
        }
        if j.creux[c] > 0 {
            t.mort[c] = true;
        }
    }
    t
}

const CONTOUR: [(i32, i32); 12] =
    [(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (1, 3), (2, 0), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3)];

/// Pour chaque fenêtre 4x4 vivante : (r0, c0, nombre de points, facteur mou)
fn fenetres(j: &Jeu, t: &Tab) -> Vec<(i32, i32, f64, f64)> {
    let mut v = Vec::with_capacity(100);
    for r0 in 0..=(j.rows - 4) {
        for c0 in 0..=(j.cols - 4) {
            let mut cnt = 0.0;
            let mut nm = 0;
            let mut vivante = true;
            for &(a, b) in CONTOUR.iter() {
                let i = ((r0 + a) * j.cols + c0 + b) as usize;
                if t.mort[i] {
                    vivante = false;
                    break;
                }
                cnt += t.own[i];
                nm += t.mou[i] as i32;
            }
            if vivante {
                v.push((r0, c0, cnt, RESA_MOLLE.powi(nm)));
            }
        }
    }
    v
}

// ---------------------------------------------------------------- caractéristiques
pub fn features(j: &Jeu, me: u8) -> Feat {
    let mut f = [0.0f64; NF];
    let n = j.n as u8;
    let t_me = tableaux(j, me);
    for (_, _, cnt, mou) in fenetres(j, &t_me) {
        for i in 0..NK {
            if cnt >= (K_MIN + i) as f64 - 1e-9 {
                f[F_ME + i] += mou;
            }
        }
    }
    for q in 0..n {
        if q == me {
            continue;
        }
        let t = tableaux(j, q);
        let mut meilleur = -1.0f64;
        for (_, _, cnt, mou) in fenetres(j, &t) {
            for i in 0..NK {
                if cnt >= (K_MIN + i) as f64 - 1e-9 {
                    f[F_ADV + i] += mou;
                }
            }
            if cnt > meilleur {
                meilleur = cnt;
            }
        }
        if meilleur >= 0.0 {
            let manque = (12.0 - meilleur).ceil() as i32;
            let reste = (j.dec[q as usize] + 10 + (2 * j.nb_points_ouverts(q)).min(10)) / 10 + 2;
            if manque <= reste {
                f[F_IMM_ADV] = 1.0;
            }
        }
        f[F_DEC_ADV] += j.dec[q as usize] as f64 / 10.0;
        f[F_OUV_ADV] += j.nb_points_ouverts(q).min(5) as f64;
        f[F_FIG_ADV] += j.nb_figures(q) as f64;
    }
    // ma victoire potentielle au prochain tour
    {
        let mut meilleur = -1.0f64;
        for (_, _, cnt, _) in fenetres(j, &t_me) {
            if cnt > meilleur {
                meilleur = cnt;
            }
        }
        if meilleur >= 0.0 {
            let manque = (12.0 - meilleur).ceil() as i32;
            let reste = (j.dec[me as usize] + 10 + (2 * j.nb_points_ouverts(me)).min(10)) / 10 + 2;
            if manque <= reste {
                f[F_IMM_ME] = 1.0;
            }
        }
    }
    // forme des points : voisinage et éloignement du centre
    {
        let (cr, cc) = ((j.rows as f64 - 1.0) / 2.0, (j.cols as f64 - 1.0) / 2.0);
        let mut n = [0.0f64; 2];
        let mut d = [0.0f64; 2];
        for c in 0..j.nb_cases() {
            let o = j.pts[c];
            if o == AUCUN || o == NEUTRE {
                continue;
            }
            let q = if o == me as i8 { 0 } else { 1 };
            let (r, k) = j.rc(c as Cell);
            n[q] += 1.0;
            d[q] += ((r as f64 - cr).powi(2) + (k as f64 - cc).powi(2)).sqrt();
            for (dr, dk) in [(0, 1), (1, 0), (1, 1), (1, -1)] {
                let (r2, k2) = (r + dr, k + dk);
                if j.dans(r2, k2) && j.pts[j.cell(r2, k2) as usize] == o {
                    f[if q == 0 { F_ADJ_ME } else { F_ADJ_ADV }] += 1.0;
                }
            }
        }
        if n[0] > 0.0 {
            f[F_CTR_ME] = d[0] / n[0];
        }
        if n[1] > 0.0 {
            f[F_CTR_ADV] = d[1] / n[1];
        }
    }
    f[F_DEC_ME] = j.dec[me as usize] as f64 / 10.0;
    f[F_OUV_ME] = j.nb_points_ouverts(me).min(5) as f64;
    f[F_FIG_ME] = j.nb_figures(me) as f64;
    for fig in &j.figs {
        if (fig.nom as usize) < N_FIG {
            if fig.owner == me {
                f[F_NOM_ME + fig.nom as usize] += 1.0;
            } else {
                f[F_NOM_ADV + fig.nom as usize] += 1.0;
            }
        }
    }
    for c in 0..j.nb_cases() {
        let o = j.pts[c];
        if o == me as i8 {
            f[F_PTS_ME] += 1.0;
            if j.boucliers[c] {
                f[F_BOU_ME] += 1.0;
            }
        } else if o != AUCUN && o != NEUTRE {
            f[F_PTS_ADV] += 1.0;
            if j.boucliers[c] {
                f[F_BOU_ADV] += 1.0;
            }
        }
        let r = j.resa[c];
        if r & (1 << me) != 0 {
            f[F_RES_ME] += 1.0;
        }
        f[F_RES_ADV] += (r & !(1u8 << me)).count_ones() as f64;
    }
    f
}

/// Plus grand nombre de points déjà alignés sur un contour 4x4 encore libre pour p (0 à 12).
pub fn meilleur_contour(j: &Jeu, p: u8) -> f64 {
    let t = tableaux(j, p);
    fenetres(j, &t).iter().map(|f| f.2).fold(0.0, f64::max)
}

pub fn produit(w: &[f64], f: &Feat) -> f64 {
    let mut s = 0.0;
    for i in 0..NF {
        s += w[i] * f[i];
    }
    s
}

pub fn evaluer(j: &Jeu, me: u8, w: &[f64]) -> f64 {
    if let Some(g) = j.gagnant {
        return if g == me { 1e9 } else { -1e9 };
    }
    if j.nul {
        return 0.0;
    }
    produit(w, &features(j, me))
}

// ---------------------------------------------------------------- cartes de cases (proxys)
struct Cartes {
    mine: Vec<f64>,
    adv: Vec<f64>,
    own: Vec<f64>,
}

fn cartes(j: &Jeu, me: u8) -> Cartes {
    let m = j.nb_cases();
    let mut c = Cartes { mine: vec![0.0; m], adv: vec![0.0; m], own: vec![0.0; m] };
    let t = tableaux(j, me);
    c.own = t.own.clone();
    for (r0, c0, cnt, mou) in fenetres(j, &t) {
        let v = G.powf(cnt) * mou;
        for &(a, b) in CONTOUR.iter() {
            c.mine[((r0 + a) * j.cols + c0 + b) as usize] += v;
        }
    }
    for q in 0..j.n as u8 {
        if q == me {
            continue;
        }
        let tq = tableaux(j, q);
        for (r0, c0, cnt, mou) in fenetres(j, &tq) {
            let v = G.powf(cnt) * mou;
            for &(a, b) in CONTOUR.iter() {
                c.adv[((r0 + a) * j.cols + c0 + b) as usize] += v;
            }
        }
    }
    c
}

fn cases_triees(j: &Jeu, me: u8, permises: &[Cell]) -> Vec<Cell> {
    let ca = cartes(j, me);
    let mut v: Vec<(f64, Cell)> = permises
        .iter()
        .map(|&c| {
            let i = c as usize;
            (ca.mine[i] * (G - 1.0) / G * (1.0 - ca.own[i]) + MENACE * ca.adv[i], c)
        })
        .collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.cmp(&b.1)));
    v.into_iter().map(|x| x.1).collect()
}

// ---------------------------------------------------------------- le bot
#[derive(Clone)]
pub struct Bot {
    pub w: Vec<f64>,
    pub prof: u32,
    pub k_poser: usize,
    pub max_formes: usize,
    pub marge: f64,
    pub sous_rech: bool, // variante : les décisions d'effet (réserver, détruire, bouclier) sont départagées par la recherche
    pub k_sous: usize,
    pub rng: Alea,
    pub sous: Option<Box<Bot>>,
    pub budget: Option<f64>,                  // secondes par décision (None = illimité)
    pub echeance: Option<std::time::Instant>, // limite de la décision en cours
}

impl Bot {
    pub fn new(w: Vec<f64>, prof: u32, graine: u64) -> Bot {
        let (k_poser, max_formes) = match prof {
            1 => (5, 120),
            _ => (4, 120),
        };
        let sous = if prof > 1 {
            let mut s = Bot::new(w.clone(), prof - 1, graine ^ 0xABCDEF);
            s.k_poser = 3;
            s.max_formes = 30;
            s.k_sous = 3;
            Some(Box::new(s))
        } else {
            None
        };
        Bot { w, prof, k_poser, max_formes, marge: 0.05, sous_rech: false, k_sous: 6, rng: Alea::new(graine), sous, budget: None, echeance: None }
    }

    fn depasse(&self) -> bool {
        self.echeance.map_or(false, |e| std::time::Instant::now() > e)
    }

    /// Fixe une durée maximale de réflexion par décision (secondes).
    pub fn avec_budget(mut self, secondes: Option<f64>) -> Bot {
        self.budget = secondes;
        self
    }

    fn un_pas(&mut self, j: &Jeu, me: u8, opts: &[Action]) -> Action {
        let mut best = opts[0].clone();
        let mut bv = f64::NEG_INFINITY;
        for a in opts {
            let mut s = j.clone();
            s.jouer(a);
            let v = evaluer(&s, me, &self.w);
            if v > bv {
                bv = v;
                best = a.clone();
            }
        }
        best
    }

    fn trier(mut v: Vec<(f64, Action)>) -> Vec<Action> {
        v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        v.into_iter().map(|x| x.1).collect()
    }

    fn reserver_liste(&self, j: &Jeu, p: u8, ligne: bool, opts: &[Action]) -> Vec<Action> {
        let ca = cartes(j, p);
        let mut v = vec![];
        for a in opts {
            let s = match a {
                Action::Reserver(c) => {
                    let i = *c as usize;
                    if j.pts[i] != AUCUN && !ligne {
                        continue;
                    }
                    ca.adv[i] * MENACE + 0.3 * ca.mine[i] * (1.0 - ca.own[i])
                }
                Action::Annuler(c) => {
                    let i = *c as usize;
                    -1e-3 + 0.3 * ca.mine[i] - 0.1 * ca.adv[i]
                }
                _ => continue,
            };
            v.push((s, a.clone()));
        }
        if v.is_empty() {
            return vec![opts[0].clone()];
        }
        Bot::trier(v)
    }

    fn detruire_liste(&self, j: &Jeu, p: u8, opts: &[Action]) -> Vec<Action> {
        let ca = cartes(j, p);
        let mut adv_val = vec![0.0; j.nb_cases()];
        for q in 0..j.n as u8 {
            if q == p {
                continue;
            }
            let tq = tableaux(j, q);
            for (r0, c0, cnt, mou) in fenetres(j, &tq) {
                let v = G.powf(cnt) * mou;
                for &(a, b) in CONTOUR.iter() {
                    adv_val[((r0 + a) * j.cols + c0 + b) as usize] += v;
                }
            }
        }
        let mut v = vec![];
        for a in opts {
            let c = match a {
                Action::Cibler(c) => *c,
                _ => continue,
            };
            let i = c as usize;
            let o = j.pts[i];
            if o == AUCUN {
                continue;
            }
            let fig_val = 1.5 * j.figs.iter().filter(|f| f.cases.contains(&c)).count() as f64;
            let s = if o == p as i8 {
                -ca.mine[i] - fig_val
            } else if o == NEUTRE {
                -0.2
            } else {
                let mut s = adv_val[i] * MENACE + fig_val;
                if j.boucliers[i] {
                    s *= 0.3;
                }
                s
            };
            v.push((s, a.clone()));
        }
        if v.is_empty() {
            return vec![opts[0].clone()];
        }
        Bot::trier(v)
    }

    fn bouclier_liste(&self, j: &Jeu, p: u8, opts: &[Action]) -> Vec<Action> {
        let ca = cartes(j, p);
        let mut v = vec![];
        for a in opts {
            if let Action::Bouclier(c) = a {
                let i = *c as usize;
                let s = ca.mine[i]
                    + if j.pts[i] == p as i8 { 1.0 } else { -9.0 }
                    + j.figs.iter().filter(|f| f.cases.contains(c)).count() as f64;
                v.push((s, a.clone()));
            }
        }
        if v.is_empty() {
            return vec![opts[0].clone()];
        }
        Bot::trier(v)
    }

    fn reserver(&self, j: &Jeu, p: u8, ligne: bool, opts: &[Action]) -> Action {
        self.reserver_liste(j, p, ligne, opts).remove(0)
    }
    fn detruire(&self, j: &Jeu, p: u8, opts: &[Action]) -> Action {
        self.detruire_liste(j, p, opts).remove(0)
    }
    fn bouclier(&self, j: &Jeu, p: u8, opts: &[Action]) -> Action {
        self.bouclier_liste(j, p, opts).remove(0)
    }

    /// Choisit parmi les meilleurs candidats (selon l'heuristique) celui dont l'issue du tour est la meilleure.
    fn choisir_parmi(&mut self, j: &Jeu, me: u8, cands: Vec<Action>) -> Action {
        let k = self.k_sous;
        let cands: Vec<Action> = cands.into_iter().take(k).collect();
        if cands.len() == 1 {
            return cands[0].clone();
        }
        self.un_pas_fin(j, me, &cands)
    }

    /// Décision rapide (niveau 0) utilisée pour terminer un tour.
    fn action_rapide(&mut self, j: &Jeu, me: u8) -> Action {
        let opts = j.actions_legales();
        if opts.len() == 1 {
            return opts[0].clone();
        }
        let agit = j.decideur().unwrap();
        match j.pile.last().unwrap() {
            Frame::Poser { .. } => {
                let cs: Vec<Cell> = opts.iter().filter_map(|a| if let Action::Poser(c) = a { Some(*c) } else { None }).collect();
                Action::Poser(cases_triees(j, agit, &cs)[0])
            }
            Frame::Tactique(_) => Action::Passer,
            Frame::Reaction { .. } => {
                if agit != me {
                    Action::Utiliser
                } else {
                    self.un_pas(j, me, &opts)
                }
            }
            Frame::Reserver { ligne, .. } => self.reserver(j, agit, *ligne, &opts),
            Frame::Detruire { .. } => self.detruire(j, agit, &opts),
            Frame::Bouclier { .. } => self.bouclier(j, agit, &opts),
            _ => {
                let mut o = opts;
                if o.len() > 12 {
                    self.rng.melanger(&mut o);
                    o.truncate(12);
                }
                self.un_pas(j, agit, &o)
            }
        }
    }

    pub fn finir_tour(&mut self, j: &mut Jeu, me: u8) {
        let mut n = 0;
        while !j.fini() && j.joueur == me && n < 400 {
            n += 1;
            let a = self.action_rapide(j, me);
            j.jouer(&a);
        }
    }

    fn valeur_fin(&mut self, j: &mut Jeu, me: u8, sim: bool) -> f64 {
        self.finir_tour(j, me);
        if sim && self.sous.is_some() && !self.depasse() && !j.fini() && j.joueur != me {
            let mut sous = self.sous.take().unwrap();
            sous.echeance = self.echeance;
            let mut n = 0;
            while !j.fini() && j.joueur != me && n < 400 {
                n += 1;
                let a = sous.choisir(j);
                j.jouer(&a);
            }
            self.sous = Some(sous);
        }
        evaluer(j, me, &self.w)
    }

    pub fn choisir(&mut self, j: &Jeu) -> Action {
        let racine = self.budget.is_some();
        if let Some(b) = self.budget {
            self.echeance = Some(std::time::Instant::now() + std::time::Duration::from_secs_f64(b));
        }
        let a = self.choisir_interne(j);
        if racine {
            self.echeance = None;
        }
        a
    }

    fn choisir_interne(&mut self, j: &Jeu) -> Action {
        let me = j.decideur().expect("partie finie");
        let opts = j.actions_legales();
        if opts.len() == 1 {
            return opts[0].clone();
        }
        match j.pile.last().unwrap() {
            Frame::Poser { .. } => self.choisir_pose(j, me, &opts),
            Frame::Tactique(_) => self.choisir_tactique(j, me, &opts),
            Frame::Reserver { ligne, .. } if self.sous_rech => {
                let l = self.reserver_liste(j, me, *ligne, &opts);
                self.choisir_parmi(j, me, l)
            }
            Frame::Detruire { .. } if self.sous_rech => {
                let l = self.detruire_liste(j, me, &opts);
                self.choisir_parmi(j, me, l)
            }
            Frame::Bouclier { .. } if self.sous_rech => {
                let l = self.bouclier_liste(j, me, &opts);
                self.choisir_parmi(j, me, l)
            }
            Frame::Reserver { ligne, .. } => self.reserver(j, me, *ligne, &opts),
            Frame::Detruire { .. } => self.detruire(j, me, &opts),
            Frame::Bouclier { .. } => self.bouclier(j, me, &opts),
            _ => {
                let mut o = opts;
                if o.len() > 25 {
                    self.rng.melanger(&mut o);
                    o.truncate(25);
                }
                self.un_pas_fin(j, me, &o)
            }
        }
    }

    fn un_pas_fin(&mut self, j: &Jeu, me: u8, opts: &[Action]) -> Action {
        let mut best = opts[0].clone();
        let mut bv = f64::NEG_INFINITY;
        for (n, a) in opts.iter().enumerate() {
            if n > 0 && self.depasse() {
                break;
            }
            let mut s = j.clone();
            s.jouer(a);
            let v = if !s.fini() && s.joueur == me { self.valeur_fin(&mut s, me, false) } else { evaluer(&s, me, &self.w) };
            if v > bv {
                bv = v;
                best = a.clone();
            }
        }
        best
    }

    pub fn candidats_pose(&self, j: &Jeu, me: u8, opts: &[Action]) -> Vec<Action> {
        let cs: Vec<Cell> = opts.iter().filter_map(|a| if let Action::Poser(c) = a { Some(*c) } else { None }).collect();
        cases_triees(j, me, &cs).into_iter().take(self.k_poser).map(Action::Poser).collect()
    }

    fn choisir_pose(&mut self, j: &Jeu, me: u8, opts: &[Action]) -> Action {
        let cands = self.candidats_pose(j, me, opts);
        if cands.len() == 1 {
            return cands[0].clone();
        }
        let mut best = cands[0].clone();
        let mut bv = f64::NEG_INFINITY;
        for (n, a) in cands.iter().enumerate() {
            if n > 0 && self.depasse() {
                break;
            }
            let mut s = j.clone();
            s.jouer(a);
            let v = self.valeur_fin(&mut s, me, true);
            if v > bv {
                bv = v;
                best = a.clone();
            }
        }
        best
    }

    pub fn candidats_tactique(&mut self, opts: &[Action]) -> Vec<Action> {
        let mut formes: Vec<Action> = opts.iter().filter(|a| matches!(a, Action::Former { .. })).cloned().collect();
        if formes.len() > self.max_formes {
            self.rng.melanger(&mut formes);
            formes.truncate(self.max_formes);
        }
        formes
    }

    fn choisir_tactique(&mut self, j: &Jeu, me: u8, opts: &[Action]) -> Action {
        let mut base = j.clone();
        base.jouer(&Action::Passer);
        let v0 = self.valeur_fin(&mut base, me, true);
        let mut best = Action::Passer;
        let mut bv = v0 + self.marge;
        let formes = self.candidats_tactique(opts);
        for a in &formes {
            if self.depasse() {
                break;
            }
            let mut s = j.clone();
            s.jouer(a);
            let v = self.valeur_fin(&mut s, me, true);
            if v > bv {
                bv = v;
                best = a.clone();
            }
        }
        best
    }

    /// Candidats étudiés pour une décision (sert à l'apprentissage par imitation).
    pub fn candidats(&mut self, j: &Jeu) -> Vec<Action> {
        let me = j.decideur().unwrap();
        let opts = j.actions_legales();
        match j.pile.last().unwrap() {
            Frame::Poser { .. } => self.candidats_pose(j, me, &opts),
            Frame::Tactique(_) => {
                let mut v = self.candidats_tactique(&opts);
                v.push(Action::Passer);
                v
            }
            _ => {
                let mut o = opts;
                if o.len() > 40 {
                    self.rng.melanger(&mut o);
                    o.truncate(40);
                }
                o
            }
        }
    }

    /// Caractéristiques de l'état atteint (tour terminé gloutonnement) après l'action a, vu par `me`.
    /// None si l'action gagne tout de suite ou termine la partie.
    pub fn features_apres(&mut self, j: &Jeu, a: &Action, me: u8) -> Option<Feat> {
        let mut s = j.clone();
        s.jouer(a);
        if !s.fini() && s.joueur == me {
            self.finir_tour(&mut s, me);
        }
        if s.fini() {
            return None;
        }
        Some(features(&s, me))
    }
}
