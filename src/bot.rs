//! Bot du Jeu de la Perm (port Rust de bot3.py) avec évaluation linéaire apprenable.
//!
//! valeur(état) = poids · caractéristiques(état)   (du point de vue d'un joueur)
//! Les poids de départ reproduisent l'évaluation écrite à la main ; ils peuvent être
//! réajustés pour imiter les parties d'un humain (voir apprendre.rs).

use crate::gabarits::gab;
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
pub const NF_ANCIEN: usize = F_NOM_ADV + N_FIG; // taille des fichiers de poids d'avant le 31 décembre 2026
pub const F_PLAN_ME: usize = NF_ANCIEN; // meilleur carré « sûr » : points + cases réservées (voir plan_fenetre)
pub const F_PLAN_ADV: usize = NF_ANCIEN + 1;
pub const F_GROS_ME: usize = NF_ANCIEN + 2; // grosses figures presque formées
pub const F_GROS_ADV: usize = NF_ANCIEN + 3;
pub const F_PERM_ME: usize = NF_ANCIEN + 4; // ascension, croix, bident
pub const F_PERM_ADV: usize = F_PERM_ME + 3;
pub const NF: usize = F_PERM_ADV + 3;

const ECHELLE: f64 = 0.05; // valeur d'un contour = ECHELLE * G^points
/// Ce que vaut, en « points de contour », une case vide que je me suis réservée.
const RESA_SURE: f64 = 0.75; // réservation irrévocable
const RESA_SIMPLE: f64 = 0.55; // réservation que l'adversaire peut annuler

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
    if k >= NF_ANCIEN {
        return ["meilleur carre sur moi", "meilleur carre sur adversaire", "grosses figures proches moi", "grosses figures proches adversaire",
            "ascension moi", "croix moi", "bident moi", "ascension adversaire", "croix adversaire", "bident adversaire"][k - NF_ANCIEN].to_string();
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
    w[F_DEC_ME] = 6.0; // 10 décans = un point de plus : ce que rapporte une spirale doit compter
    w[F_DEC_ADV] = -6.0;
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
    w[F_PLAN_ME] = 2.0 * s;
    w[F_PLAN_ADV] = -2.0 * s * MENACE;
    w[F_GROS_ME] = 0.4;
    w[F_GROS_ADV] = -2.5;
    for (i, b) in [3.0, 6.0, 4.0].iter().enumerate() {
        w[F_PERM_ME + i] = *b;
        w[F_PERM_ADV + i] = -*b;
    }
    w
}

pub fn lire_poids(chemin: &str) -> Option<Vec<f64>> {
    let t = std::fs::read_to_string(chemin).ok()?;
    let v: Vec<f64> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() == NF {
        Some(v)
    } else if v.len() == NF_ANCIEN {
        // ancien fichier : on complète avec les nouvelles caractéristiques
        let mut v = v;
        v.extend_from_slice(&poids_defaut()[NF_ANCIEN..]);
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
        if j.creux[c] > 0 || !j.existe[c] {
            t.mort[c] = true;
        }
    }
    t
}

pub const CONTOUR: [(i32, i32); 12] =
    [(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (1, 3), (2, 0), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3)];

/// Pour chaque fenêtre 4x4 vivante : (r0, c0, nombre de points, facteur mou, plan).
/// Le « plan » mesure une victoire lointaine mais sûre : les points, plus une part pour chaque case manquante
/// déjà réservée (l'adversaire ne peut plus la bloquer), plus un bonus si TOUTES les cases manquantes le sont.
fn fenetres(j: &Jeu, t: &Tab, p: u8) -> Vec<(i32, i32, f64, f64, f64)> {
    let mut v = Vec::with_capacity(100);
    for r0 in 0..=(j.rows - 4) {
        for c0 in 0..=(j.cols - 4) {
            let mut cnt = 0.0;
            let mut nm = 0;
            let (mut plan, mut libres) = (0.0, 0);
            let mut vivante = true;
            for &(a, b) in CONTOUR.iter() {
                let i = ((r0 + a) * j.cols + c0 + b) as usize;
                if t.mort[i] {
                    vivante = false;
                    break;
                }
                cnt += t.own[i];
                nm += t.mou[i] as i32;
                if t.own[i] > 0.0 {
                    plan += t.own[i] + if j.boucliers[i] { 0.12 } else { 0.0 };
                } else if j.resa[i] & (1 << p) != 0 {
                    plan += if j.resa_ligne[i] & (1 << p) != 0 { RESA_SURE } else { RESA_SIMPLE };
                } else {
                    libres += 1;
                }
            }
            if vivante {
                if libres == 0 {
                    plan += 0.6;
                }
                v.push((r0, c0, cnt, RESA_MOLLE.powi(nm), plan));
            }
        }
    }
    v
}

/// Décans que le joueur touchera à son prochain tour (en plus de ce qu'il a).
fn revenu(j: &Jeu, p: u8) -> i32 {
    let o = j.nb_points_ouverts(p);
    10 + j.niveau(p) + (2 * o).min(j.regles.plafond_dividende) + if j.ascension_active(p) { 2 * o } else { 0 }
}

// ---------------------------------------------------------------- grosses figures en préparation
pub struct Menace {
    pub danger: f64,
    pub vides: Vec<Cell>,  // cases à occuper ou à réserver pour la bloquer
    pub points: Vec<Cell>, // points déjà en place (à détruire)
}

/// Les grosses figures que le joueur q peut former bientôt (une menace au plus par figure).
fn grosses_figures(j: &Jeu, q: u8) -> Vec<Menace> {
    let mut res = vec![];
    let deck = &j.decks[q as usize];
    if ![RASE, SPIRALE, SACRIFICE5, CROIX].iter().any(|n| deck.contains(n) && j.disponible(q, *n)) {
        return res;
    }
    let u = j.utilisables(q);
    // pendant son propre tour, il a déjà touché ses décans
    let k = ((j.dec[q as usize] + if j.joueur == q { 0 } else { revenu(j, q) }) / 10).max(1);
    for nom in [RASE, SPIRALE, SACRIFICE5, CROIX] {
        if !deck.contains(&nom) || !j.disponible(q, nom) {
            continue;
        }
        let valeur = match nom {
            RASE => {
                // ce que le rasage coûterait : la différence entre mon meilleur contour avant et après
                // (depuis la v4 le rasage détruit aussi les points fermés de celui qui le joue : on retranche sa perte)
                let mut v = 10.0;
                for p in 0..j.n as u8 {
                    if p == q && !j.regles.v4 {
                        continue;
                    }
                    let mut t = tableaux(j, p);
                    let max = |t: &Tab| fenetres(j, t, p).iter().map(|f| f.2).fold(0.0, f64::max);
                    let avant = max(&t);
                    let mut perte = 0.0;
                    for c in 0..j.nb_cases() {
                        if j.fermes[c] != 0 && j.pts[c] != AUCUN && !j.boucliers[c] && (j.regles.v4 || j.pts[c] != q as i8) {
                            t.own[c] = 0.0;
                            if j.pts[c] == p as i8 {
                                perte += 2.0;
                            }
                        }
                    }
                    perte += ECHELLE * (G.powf(avant) - G.powf(max(&t)));
                    v += if p == q { -perte } else { perte };
                }
                let v = f64::max(v, 0.0);
                v
            }
            CROIX => 10.0,
            SACRIFICE5 => 5.0,
            _ => 0.0,
        };
        let mut best: Option<Menace> = None;
        for g in gab(nom as usize, j.regles.version()) {
            if nom == SPIRALE && g.n < j.regles.spirale_min {
                continue;
            }
            let val = if nom == SPIRALE { 8.0 * g.n as f64 } else { valeur };
            if best.as_ref().map_or(false, |b| b.danger >= val) {
                continue;
            }
            for r in 0..j.rows {
                'place: for c in 0..j.cols {
                    let mut manque = 0;
                    for &(a, b) in g.pts {
                        if !j.dans(r + a, c + b) {
                            continue 'place;
                        }
                        let x = j.cell(r + a, c + b);
                        if u[x as usize] {
                            continue;
                        }
                        manque += 1;
                        if manque > k + 1 || !j.peut_poser(q, x, false) {
                            continue 'place;
                        }
                    }
                    if manque as usize == g.pts.len() {
                        continue; // rien n'est encore en place
                    }
                    let danger = val * if manque <= k { 1.0 - 0.05 * manque as f64 } else { 0.3 };
                    if best.as_ref().map_or(true, |b| danger > b.danger) {
                        let cs: Vec<Cell> = g.pts.iter().map(|&(a, b)| j.cell(r + a, c + b)).collect();
                        let (points, vides) = cs.into_iter().partition(|&x| u[x as usize]);
                        best = Some(Menace { danger, vides, points });
                    }
                }
            }
        }
        res.extend(best);
    }
    res.sort_by(|a, b| b.danger.partial_cmp(&a.danger).unwrap());
    res
}

// ---------------------------------------------------------------- caractéristiques
pub fn features(j: &Jeu, me: u8) -> Feat {
    let mut f = [0.0f64; NF];
    let n = j.n as u8;
    let t_me = tableaux(j, me);
    for (_, _, cnt, mou, plan) in fenetres(j, &t_me, me) {
        f[F_PLAN_ME] = f64::max(f[F_PLAN_ME], G.powf(plan) * mou);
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
        for (_, _, cnt, mou, plan) in fenetres(j, &t, q) {
            f[F_PLAN_ADV] = f64::max(f[F_PLAN_ADV], G.powf(plan) * mou);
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
            let reste = (j.dec[q as usize] + revenu(j, q)) / 10 + 2;
            if manque <= reste {
                f[F_IMM_ADV] = 1.0;
            }
        }
        f[F_GROS_ADV] += grosses_figures(j, q).iter().map(|m| m.danger).sum::<f64>();
        f[F_DEC_ADV] += j.dec[q as usize] as f64 / 10.0;
        f[F_OUV_ADV] += j.nb_points_ouverts(q).min(5) as f64;
        f[F_FIG_ADV] += j.nb_figures(q) as f64;
    }
    // ma victoire potentielle au prochain tour
    {
        let mut meilleur = -1.0f64;
        for (_, _, cnt, _, _) in fenetres(j, &t_me, me) {
            if cnt > meilleur {
                meilleur = cnt;
            }
        }
        if meilleur >= 0.0 {
            let manque = (12.0 - meilleur).ceil() as i32;
            let reste = (j.dec[me as usize] + revenu(j, me)) / 10 + 2;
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
    f[F_GROS_ME] = grosses_figures(j, me).iter().map(|m| m.danger).sum::<f64>();
    f[F_DEC_ME] = j.dec[me as usize] as f64 / 10.0;
    f[F_OUV_ME] = j.nb_points_ouverts(me).min(5) as f64;
    f[F_FIG_ME] = j.nb_figures(me) as f64;
    for fig in &j.figs {
        if let Some(i) = [ASCENSION, CROIX, BIDENT].iter().position(|&n| n == fig.nom) {
            f[if fig.owner == me { F_PERM_ME } else { F_PERM_ADV } + i] += 1.0;
        }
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
    fenetres(j, &t, p).iter().map(|f| f.2).fold(0.0, f64::max)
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

fn cartes(j: &Jeu, me: u8, planifier: bool) -> Cartes {
    let m = j.nb_cases();
    let mut c = Cartes { mine: vec![0.0; m], adv: vec![0.0; m], own: vec![0.0; m] };
    let t = tableaux(j, me);
    c.own = t.own.clone();
    for (r0, c0, cnt, mou, plan) in fenetres(j, &t, me) {
        let v = G.powf(if planifier { plan } else { cnt }) * mou; // on complète d'abord le carré déjà réservé
        for &(a, b) in CONTOUR.iter() {
            c.mine[((r0 + a) * j.cols + c0 + b) as usize] += v;
        }
    }
    for q in 0..j.n as u8 {
        if q == me {
            continue;
        }
        let tq = tableaux(j, q);
        for (r0, c0, cnt, mou, _) in fenetres(j, &tq, q) {
            let v = G.powf(cnt) * mou;
            for &(a, b) in CONTOUR.iter() {
                c.adv[((r0 + a) * j.cols + c0 + b) as usize] += v;
            }
        }
    }
    c
}

fn cases_triees(j: &Jeu, me: u8, permises: &[Cell], planifier: bool) -> Vec<Cell> {
    let ca = cartes(j, me, planifier);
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
    #[allow(dead_code)]
    pub prof: u32,
    pub plan: bool, // stratégie du 31 décembre 2026 (carrés entiers, blocage des grosses figures)
    pub k_poser: usize,
    pub max_formes: usize,
    pub marge: f64,
    pub sous_rech: bool, // variante : les décisions d'effet (réserver, détruire, bouclier) sont départagées par la recherche
    pub k_sous: usize,
    pub rng: Alea,
    pub sous: Option<Box<Bot>>,
    pub budget: Option<f64>,                  // secondes par décision (None = illimité)
    pub echeance: Option<crate::temps::Instant>, // limite de la décision en cours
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
        Bot { w, prof, plan: true, k_poser, max_formes, marge: 0.05, sous_rech: false, k_sous: 6, rng: Alea::new(graine), sous, budget: None, echeance: None }
    }

    /// Ancienne stratégie (pour comparer) : sans plan ni blocage des grosses figures.
    pub fn ancien(mut self) -> Bot {
        self.plan = false;
        for x in self.w[NF_ANCIEN..].iter_mut() {
            *x = 0.0;
        }
        self.sous = self.sous.take().map(|s| Box::new(s.ancien()));
        self
    }

    fn depasse(&self) -> bool {
        self.echeance.map_or(false, |e| crate::temps::Instant::now() > e)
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

    /// Réservations : on vise un carré ENTIER (le même d'une réservation à l'autre), sauf s'il est plus
    /// urgent de couper un carré ou une grosse figure de l'adversaire.
    fn reserver_plan(&self, j: &Jeu, p: u8, ligne: bool, n: i32, opts: &[Action]) -> Vec<Action> {
        let m = j.nb_cases();
        let mut permis = vec![false; m];
        for a in opts {
            if let Action::Reserver(c) = a {
                permis[*c as usize] = true;
            }
        }
        let part = if ligne { RESA_SURE } else { RESA_SIMPLE };
        // attaque : gain par réservation si l'on termine ce carré
        let mut attaque = vec![0.0f64; m];
        let t = tableaux(j, p);
        for (r0, c0, _, mou, plan) in fenetres(j, &t, p) {
            let manque: Vec<usize> = CONTOUR
                .iter()
                .map(|&(a, b)| ((r0 + a) * j.cols + c0 + b) as usize)
                .filter(|&i| t.own[i] == 0.0 && permis[i] && j.resa[i] & (1 << p) == 0)
                .collect();
            if manque.is_empty() {
                continue;
            }
            let k = manque.len().min(n.max(1) as usize);
            let fin = plan + k as f64 * part + if k == manque.len() { 0.6 } else { 0.0 };
            let gain = (G.powf(fin) - G.powf(plan)) * mou / k as f64;
            for i in manque {
                attaque[i] = attaque[i].max(gain);
            }
        }
        // défense : ce que la case apporte à l'adversaire
        let ca = cartes(j, p, true);
        let coupe = if ligne { 1.0 } else { 1.0 - RESA_MOLLE };
        let mut blocage = vec![0.0f64; m];
        let mut plan_adv = vec![0.0f64; m];
        for q in (0..j.n as u8).filter(|&q| q != p) {
            for me in grosses_figures(j, q) {
                for &c in &me.vides {
                    blocage[c as usize] += me.danger / ECHELLE;
                }
            }
            let tq = tableaux(j, q);
            for (r0, c0, _, mou, plan) in fenetres(j, &tq, q) {
                for &(a, b) in CONTOUR.iter() {
                    let i = ((r0 + a) * j.cols + c0 + b) as usize;
                    plan_adv[i] = plan_adv[i].max(G.powf(plan) * mou * (1.0 - G.powf(-RESA_SIMPLE)));
                }
            }
        }
        let mut v = vec![];
        for a in opts {
            let s = match a {
                Action::Reserver(c) => {
                    let i = *c as usize;
                    if j.pts[i] != AUCUN {
                        1e-6 * ca.mine[i] // sous un point : sans intérêt immédiat
                    } else {
                        ca.adv[i] * MENACE * coupe + attaque[i] + blocage[i]
                    }
                }
                Action::Annuler(c) => plan_adv[*c as usize] * MENACE + 0.3 * ca.mine[*c as usize],
                _ => continue,
            };
            v.push((s, a.clone()));
        }
        if v.is_empty() {
            return vec![opts[0].clone()];
        }
        Bot::trier(v)
    }

    /// Cases à débloquer hors du plateau : on complète un carré à cheval sur le bord, que l'adversaire ne pourra pas occuper.
    fn debloquer(&self, j: &Jeu, p: u8, n: i32, opts: &[Action]) -> Action {
        let mut best = (f64::NEG_INFINITY, None);
        for r0 in 0..=(j.rows - 4) {
            'f: for c0 in 0..=(j.cols - 4) {
                let (mut plan, mut neuves, mut premiere) = (0.0, 0, None);
                for &(a, b) in CONTOUR.iter() {
                    let i = ((r0 + a) * j.cols + c0 + b) as usize;
                    if !j.existe[i] {
                        neuves += 1;
                        premiere = premiere.or(Some(i as Cell));
                    } else if j.pts[i] == p as i8 || j.pts[i] == NEUTRE {
                        plan += 1.0;
                    } else if j.pts[i] != AUCUN || j.creux[i] > 0 || j.resa[i] & !(1u8 << p) != 0 {
                        continue 'f;
                    } else if j.resa[i] & (1 << p) != 0 {
                        plan += RESA_SIMPLE;
                    }
                }
                if neuves == 0 {
                    continue;
                }
                let v = plan + RESA_SIMPLE * neuves.min(n) as f64 - 2.0 * (neuves - n).max(0) as f64;
                if v > best.0 {
                    best = (v, premiere);
                }
            }
        }
        best.1.map(Action::Debloquer).filter(|a| opts.contains(a)).unwrap_or_else(|| opts[0].clone())
    }

    /// Bident : les meilleures réservations et les meilleurs boucliers, départagés par l'évaluation.
    fn bident(&mut self, j: &Jeu, p: u8, opts: &[Action]) -> Action {
        let mut c: Vec<Action> = self.reserver_plan(j, p, false, 1, opts).into_iter().filter(|a| matches!(a, Action::Reserver(_))).take(2).collect();
        c.extend(self.bouclier_liste(j, p, opts).into_iter().filter(|a| matches!(a, Action::Bouclier(x) if j.pts[*x as usize] == p as i8)).take(2));
        if c.is_empty() {
            return Action::Stop;
        }
        self.un_pas(j, p, &c)
    }

    fn reserver_liste(&self, j: &Jeu, p: u8, ligne: bool, opts: &[Action]) -> Vec<Action> {
        if self.plan {
            let n = if let Some(Frame::Reserver { n, .. }) = j.pile.last() { *n } else { 1 };
            return self.reserver_plan(j, p, ligne, n, opts);
        }
        let ca = cartes(j, p, self.plan);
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
        let ca = cartes(j, p, self.plan);
        let mut adv_val = vec![0.0; j.nb_cases()];
        for q in 0..j.n as u8 {
            if q == p {
                continue;
            }
            let tq = tableaux(j, q);
            for (r0, c0, cnt, mou, _) in fenetres(j, &tq, q) {
                let v = G.powf(cnt) * mou;
                for &(a, b) in CONTOUR.iter() {
                    adv_val[((r0 + a) * j.cols + c0 + b) as usize] += v;
                }
            }
        }
        if self.plan {
            for q in (0..j.n as u8).filter(|&q| q != p) {
                for m in grosses_figures(j, q) {
                    for &c in &m.points {
                        adv_val[c as usize] += m.danger / ECHELLE;
                    }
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
        let ca = cartes(j, p, self.plan);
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
                Action::Poser(cases_triees(j, agit, &cs, self.plan)[0])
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
            Frame::Debloquer { n, .. } => self.debloquer(j, agit, *n, &opts),
            Frame::Bident { .. } => self.bident(j, agit, &opts),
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
        // une grosse figure laissée à portée de l'adversaire coûte cher, même si sa réponse simulée n'en tire pas tout de suite parti
        let mut malus = 0.0;
        if sim && self.plan && self.sous.is_some() && !j.fini() {
            for q in (0..j.n as u8).filter(|&q| q != me) {
                malus += self.w[F_GROS_ADV] * grosses_figures(j, q).iter().map(|m| m.danger).sum::<f64>();
            }
        }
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
        evaluer(j, me, &self.w) + malus
    }

    pub fn choisir(&mut self, j: &Jeu) -> Action {
        let racine = self.budget.is_some();
        if let Some(b) = self.budget {
            self.echeance = Some(crate::temps::Instant::now() + std::time::Duration::from_secs_f64(b));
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
            Frame::Debloquer { n, .. } => self.debloquer(j, me, *n, &opts),
            Frame::Bident { .. } => self.bident(j, me, &opts),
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
        let mut v: Vec<Cell> = cases_triees(j, me, &cs, self.plan).into_iter().take(self.k_poser).collect();
        if self.plan {
            // cases qui bloquent la plus grosse figure adverse, et celle qui avance la mienne
            for q in 0..j.n as u8 {
                if let Some(m) = grosses_figures(j, q).first() {
                    for &c in m.vides.iter().take(if q == me { 1 } else { 2 }) {
                        if !v.contains(&c) && cs.contains(&c) {
                            v.push(c);
                        }
                    }
                }
            }
        }
        v.into_iter().map(Action::Poser).collect()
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
        let mut formes = self.candidats_tactique(opts);
        if self.plan && self.sous.is_some() && formes.len() > 1 {
            // tri rapide sans simuler l'adversaire : le temps de réflexion va aux figures les plus prometteuses
            let mut v = vec![];
            for a in formes {
                let mut s = j.clone();
                s.jouer(&a);
                v.push((if self.depasse() { -1e12 } else { self.valeur_fin(&mut s, me, false) }, a));
            }
            formes = Bot::trier(v);
            formes.truncate(16);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn partie(deck: Vec<u8>) -> Jeu {
        let mut r = Regles::default();
        r.premier_ferme = false;
        Jeu::new(vec![deck.clone(), deck], 12, 12, r, 0)
    }

    #[test]
    fn le_bot_reserve_un_carre_entier() {
        for ligne in [true, false] {
            let mut j = partie(vec![LIGNE, RESA_FIG, ANGLE, ZIGZAG, NIVEAU]);
            for (r, c) in [(5, 5), (5, 6)] {
                let i = j.cell(r, c) as usize;
                j.pts[i] = 0;
            }
            j.pile = vec![Frame::Tactique(0), Frame::Reserver { p: 0, n: 10, ligne }];
            let mut bot = Bot::new(poids_defaut(), 1, 3);
            for _ in 0..10 {
                let a = bot.choisir(&j);
                assert!(matches!(a, Action::Reserver(_)));
                j.jouer(&a);
            }
            let entier = (0..9).any(|r0| (0..9).any(|c0| CONTOUR.iter().all(|&(a, b)| {
                let i = ((r0 + a) * 12 + c0 + b) as usize;
                j.pts[i] == 0 || j.resa[i] == 1
            })));
            assert!(entier, "les 10 réservations et les 2 points doivent former un seul carré");
        }
    }

    #[test]
    fn le_bot_bloque_les_grosses_figures() {
        // l'adversaire a presque sa figure : le bot (qui n'a qu'un point) doit poser sur une case qui manque
        for (nom, places) in [(SPIRALE, vec![(1, 1), (1, 2), (2, 1)]), (RASE, vec![(0, 0), (0, 1), (1, 2), (2, 2)])] {
            let mut j = partie(vec![nom, LIGNE, ANGLE, DESTRUCTION_O, DESTRUCTION2]);
            for &(r, c) in &places {
                let i = j.cell(r + 4, c + 4) as usize;
                j.pts[i] = 1;
            }
            // de quoi perdre au rasage : des points fermés, dispersés (rien de plus urgent à faire)
            for (r, c) in [(0, 9), (1, 11), (3, 10), (9, 0), (10, 10), (11, 3), (11, 8), (2, 0)] {
                let i = j.cell(r, c) as usize;
                j.pts[i] = 0;
                j.fermes[i] = 1;
            }
            let avant = grosses_figures(&j, 1);
            assert!(!avant.is_empty());
            j.pile = vec![Frame::Echeance(0), Frame::Tactique(0), Frame::Poser { p: 0, n: 1, mode: Mode::Formation }];
            let a = Bot::new(poids_defaut(), 2, 3).choisir(&j);
            j.jouer(&a);
            let apres: f64 = grosses_figures(&j, 1).iter().map(|m| m.danger).sum();
            assert!(apres < avant[0].danger, "figure {} non bloquée par {}", nom, j.texte_action(&a));
        }
    }

    #[test]
    fn une_victoire_sure_vaut_mieux_qu_une_course_fragile() {
        let w = poids_defaut();
        let contour = |j: &Jeu| CONTOUR.iter().map(|&(a, b)| j.cell(4 + a, 4 + b) as usize).collect::<Vec<_>>();
        // 7 points et 5 cases libres (un seul point adverse suffit à tout couper)…
        let mut fragile = partie(vec![LIGNE, RESA_FIG, ANGLE, ZIGZAG, NIVEAU]);
        for i in contour(&fragile).into_iter().take(7) {
            fragile.pts[i] = 0;
        }
        // … contre 6 points et 6 cases réservées pour toujours
        let mut sure = partie(vec![LIGNE, RESA_FIG, ANGLE, ZIGZAG, NIVEAU]);
        for (k, i) in contour(&sure).into_iter().enumerate() {
            if k < 6 {
                sure.pts[i] = 0;
            } else {
                sure.resa[i] = 1;
                sure.resa_ligne[i] = 1;
            }
        }
        assert!(evaluer(&sure, 0, &w) > evaluer(&fragile, 0, &w));
    }
}
