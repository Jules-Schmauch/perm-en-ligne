//! Casse-têtes : positions préparées, solveur exact d'un tour, et générateur.
//!
//! Deux sortes de problèmes :
//!   - « gagner »   : former son carré pendant ce tour ;
//!   - « survivre » : jouer son tour de façon que l'adversaire ne puisse pas gagner au tour suivant.
//! Le solveur explore TOUTES les suites de coups utiles d'un tour (avec mémoire des positions déjà vues).

use crate::bot::{Alea, CONTOUR};
use crate::gabarits::NOMS;
use crate::jeu::*;
use crate::partie::{id_figure, trouver};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

pub const TEXTE: &str = include_str!("casse_tetes.txt");
/// Nombre de positions explorées au plus avant d'abandonner.
pub const LIMITE: usize = 400_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum But {
    Gagner,
    Survivre,
}

#[derive(Clone, Debug)]
pub struct Enigme {
    pub id: usize,
    pub titre: String,
    pub but: But,
    pub niveau: u8,
    pub taille: i32,
    pub poses: i32,
    pub decks: [Vec<u8>; 2],
    /// (ligne, colonne, propriétaire ou NEUTRE, fermé, bouclier)
    pub points: Vec<(i32, i32, i8, bool, bool)>,
    /// (ligne, colonne, propriétaire, définitive)
    pub resas: Vec<(i32, i32, u8, bool)>,
    pub solutions: Vec<Vec<String>>,
}

impl Enigme {
    /// La position de départ : au joueur 1 (indice 0) de poser ses points.
    pub fn jeu(&self) -> Jeu {
        let mut r = Regles::default();
        r.premier_ferme = false;
        let mut j = Jeu::new(self.decks.to_vec(), self.taille, self.taille, r, 0);
        for &(l, c, o, ferme, bouclier) in &self.points {
            let i = j.cell(l, c) as usize;
            j.pts[i] = o;
            j.boucliers[i] = bouclier;
            if ferme && o >= 0 {
                j.fermes[i] = 1 << o;
            }
        }
        for &(l, c, o, def) in &self.resas {
            let i = j.cell(l, c) as usize;
            j.resa[i] |= 1 << o;
            if def {
                j.resa_ligne[i] |= 1 << o;
            }
        }
        j.dec = vec![10 * self.poses, 0];
        j.pile = vec![Frame::Echeance(0), Frame::Tactique(0), Frame::Poser { p: 0, n: self.poses, mode: Mode::Formation }];
        j
    }

    pub fn texte(&self) -> String {
        let d = |v: &Vec<u8>| v.iter().map(|&i| NOMS[i as usize]).collect::<Vec<_>>().join(",");
        let mut s = format!(
            "E {}\nB {} {} {} {} {} {}\nL",
            self.titre,
            if self.but == But::Gagner { "gagner" } else { "survivre" },
            self.niveau,
            self.taille,
            self.poses,
            d(&self.decks[0]),
            d(&self.decks[1])
        );
        for &(r, c, o, f, b) in &self.points {
            s.push_str(&format!(" {},{},{}{}{}", r, c, if o == NEUTRE { "n".into() } else { o.to_string() }, if f { "f" } else { "o" }, if b { "b" } else { "" }));
        }
        if !self.resas.is_empty() {
            s.push_str("\nR");
            for &(r, c, o, l) in &self.resas {
                s.push_str(&format!(" {},{},{}{}", r, c, o, if l { "l" } else { "s" }));
            }
        }
        for v in &self.solutions {
            s.push_str(&format!("\nS {}", v.join(" / ")));
        }
        s.push('\n');
        s
    }
}

/// Lit le fichier de casse-têtes.
pub fn lire(texte: &str) -> Vec<Enigme> {
    let mut v: Vec<Enigme> = vec![];
    for l in texte.lines() {
        let Some((cle, reste)) = l.split_once(' ') else { continue };
        let m: Vec<&str> = reste.split_whitespace().collect();
        if cle == "E" {
            v.push(Enigme { id: v.len() + 1, titre: reste.to_string(), but: But::Gagner, niveau: 1, taille: 9, poses: 1, decks: [vec![], vec![]], points: vec![], resas: vec![], solutions: vec![] });
            continue;
        }
        let Some(e) = v.last_mut() else { continue };
        match cle {
            "B" => {
                e.but = if m[0] == "gagner" { But::Gagner } else { But::Survivre };
                e.niveau = m[1].parse().unwrap();
                e.taille = m[2].parse().unwrap();
                e.poses = m[3].parse().unwrap();
                for k in 0..2 {
                    e.decks[k] = m[4 + k].split(',').map(|n| id_figure(n).expect("figure")).collect();
                }
            }
            "L" => {
                for x in m {
                    let q: Vec<&str> = x.split(',').collect();
                    let o = if q[2].starts_with('n') { NEUTRE } else { q[2][..1].parse().unwrap() };
                    e.points.push((q[0].parse().unwrap(), q[1].parse().unwrap(), o, q[2].contains('f'), q[2].contains('b')));
                }
            }
            "R" => {
                for x in m {
                    let q: Vec<&str> = x.split(',').collect();
                    e.resas.push((q[0].parse().unwrap(), q[1].parse().unwrap(), q[2][..1].parse().unwrap(), q[2].ends_with('l')));
                }
            }
            "S" => e.solutions.push(reste.split(" / ").map(|x| x.to_string()).collect()),
            _ => {}
        }
    }
    v
}

// ---------------------------------------------------------------- solveur
fn cle(j: &Jeu) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&j.pts, &j.fermes, &j.resa, &j.resa_ligne, &j.boucliers, &j.dec, j.usages, j.tour_n, &j.pile, &j.restes).hash(&mut h);
    for f in &j.figs {
        (f.owner, f.nom, &f.cases, f.pointille).hash(&mut h);
    }
    h.finish()
}

/// Le joueur p peut-il encore former un carré pendant ce tour ? (false = certainement pas)
fn espoir(j: &Jeu, p: u8) -> bool {
    analyse(j, p, None)
}

/// Au plus : points encore posables, points destructibles, et peut-on annuler des réservations ?
fn portee(j: &Jeu, p: u8) -> (i32, i32, bool) {
    let attente: i32 = j.pile.iter().map(|f| if let Frame::Poser { p: q, n, .. } = f { if *q == p { *n } else { 0 } } else { 0 }).sum();
    let attente = attente + j.pile.iter().filter(|f| matches!(f, Frame::PoserA { .. })).count() as i32;
    let d = &j.decks[p as usize];
    let a = |n: u8| d.contains(&n) && j.disponible(p, n);
    let u = j.utilisables(p).iter().filter(|x| **x).count() as i32;
    let miens = (0..j.nb_cases()).filter(|&c| j.pts[c] == p as i8 || j.pts[c] == NEUTRE).count() as i32;
    // points ouverts dont on pourra disposer au mieux
    let mut ouverts = u + attente;
    let mut bonus = 0;
    if a(ANGLE) {
        ouverts += 2;
        bonus += 2;
    }
    if a(NEUTRE_FIG) {
        ouverts += 1;
        bonus += 1;
    }
    if a(OUVERTURE) {
        ouverts += 3;
    }
    if a(OUVERTURE_FIG) || a(BORD) || a(SACRIFICE_OUV) || j.pile.iter().any(|f| matches!(f, Frame::OuvrirPropres { .. } | Frame::OuvrirN { .. } | Frame::OuvrirFig { .. } | Frame::OuvrirBord { .. })) {
        ouverts += miens;
    }
    if a(TROIS_POINTS) && ouverts >= 3 {
        bonus += 4;
    }
    if a(SACRIFICE5) && ouverts >= 5 {
        bonus += 5;
    }
    if j.pile.iter().any(|f| matches!(f, Frame::Sacrifier { .. })) {
        bonus += 5;
    }
    let fois = |k: i32| ouverts / k;
    if a(CHEVRON) {
        bonus += 3 * fois(3);
    }
    let mut detr: i32 = j.pile.iter().map(|f| if let Frame::Detruire { n, .. } = f { *n } else { 0 }).sum();
    if j.pile.iter().any(|f| matches!(f, Frame::Detruire { apres: Apres::Remplacer, .. })) {
        bonus += 1;
    }
    if a(REMPLACEMENT) {
        bonus += fois(4);
        detr += fois(4);
    }
    if a(DESTRUCTION_O) {
        detr += fois(3);
    }
    if a(DESTRUCTION2) {
        detr += 2 * fois(4);
    }
    if a(RASE) && ouverts >= 5 {
        detr += 100;
    }
    let annule = a(RESA_FIG) || a(LIGNE) || j.pile.iter().any(|f| matches!(f, Frame::Reserver { .. }));
    (attente + bonus, detr, annule)
}

/// Y a-t-il un carré à portée de p ce tour-ci ?
/// Avec `cases`, marque aussi toutes les cases vides des carrés encore possibles.
fn analyse(j: &Jeu, p: u8, mut cases: Option<&mut Vec<bool>>) -> bool {
    let (max, detr, annule) = portee(j, p);
    let mut trouve = false;
    for r0 in 0..=(j.rows - 4) {
        'f: for c0 in 0..=(j.cols - 4) {
            let (mut manque, mut bloc) = (0, 0);
            for &(x, y) in CONTOUR.iter() {
                let i = ((r0 + x) * j.cols + c0 + y) as usize;
                if !j.existe[i] {
                    continue 'f;
                }
                if j.pts[i] == p as i8 || j.pts[i] == NEUTRE {
                    continue;
                }
                manque += 1;
                if j.pts[i] != AUCUN {
                    bloc += 1;
                }
                if j.resa[i] & !(1u8 << p) != 0 && (!annule || j.resa_ligne[i] & !(1u8 << p) != 0) {
                    continue 'f;
                }
                if manque > max || bloc > detr {
                    continue 'f;
                }
            }
            match cases.as_deref_mut() {
                None => return true,
                Some(v) => {
                    trouve = true;
                    for &(x, y) in CONTOUR.iter() {
                        v[((r0 + x) * j.cols + c0 + y) as usize] = true;
                    }
                }
            }
        }
    }
    trouve
}

/// Cases où poser un point peut servir : dans un carré encore possible, ou dans une figure encore formable.
fn poses_utiles(j: &Jeu, p: u8, mode: Mode, acts: Vec<Action>) -> Vec<Action> {
    let d = &j.decks[p as usize];
    if d.contains(&LIGNE) || d.contains(&DIAGONALE) || d.contains(&SPIRALE) || d.contains(&CROIX) {
        return acts;
    }
    let mut bon = vec![false; j.nb_cases()];
    analyse(j, p, Some(&mut bon));
    let rouvre = [OUVERTURE, OUVERTURE_FIG, BORD, SACRIFICE_OUV].iter().any(|n| d.contains(n));
    if mode != Mode::ExtraClose || rouvre {
        let u = j.utilisables(p);
        let mut reste: i32 = j.pile.iter().map(|f| if let Frame::Poser { n, .. } = f { *n } else { 0 }).sum();
        reste += if d.contains(&ANGLE) && j.disponible(p, ANGLE) { 2 } else { 0 };
        reste += if d.contains(&NEUTRE_FIG) && j.disponible(p, NEUTRE_FIG) { 1 } else { 0 };
        if d.contains(&TROIS_POINTS) || d.contains(&CHEVRON) || d.contains(&REMPLACEMENT) || d.contains(&SACRIFICE5) {
            reste += if rouvre { 8 } else { 0 };
        }
        for &nom in d.iter() {
            if !j.disponible(p, nom) {
                continue;
            }
            for g in crate::gabarits::gab(nom as usize, j.regles.version()) {
                for r0 in 0..j.rows {
                    'g: for c0 in 0..j.cols {
                        let mut vides = [0usize; 9];
                        let mut n = 0;
                        for &(a, b) in g.pts {
                            if !j.existe_en(r0 + a, c0 + b) {
                                continue 'g;
                            }
                            let c = j.cell(r0 + a, c0 + b) as usize;
                            if u[c] || (rouvre && j.pts[c] == p as i8) {
                                continue;
                            }
                            // (une case occupée peut se libérer par destruction : on la compte comme libre)
                            vides[n] = c;
                            n += 1;
                            if n as i32 > reste {
                                continue 'g;
                            }
                        }
                        for &c in &vides[..n] {
                            bon[c] = true;
                        }
                    }
                }
            }
        }
    }
    let (mut v, mut perdu) = (vec![], false);
    for a in acts {
        if let Action::Poser(c) = &a {
            if bon[*c as usize] || !perdu {
                perdu |= !bon[*c as usize]; // un seul coup « pour rien » suffit
                v.push(a);
            }
        }
    }
    v
}

/// Actions qui peuvent servir à gagner pendant ce tour : réserver ou protéger n'y change rien, un seul représentant suffit.
fn utiles(j: &Jeu, p: u8) -> Vec<Action> {
    let acts = j.actions_legales();
    match j.pile.last() {
        Some(Frame::Reserver { .. }) => {
            let mut v: Vec<Action> = acts.iter().filter(|a| matches!(a, Action::Annuler(_))).cloned().collect();
            v.extend(acts.iter().find(|a| matches!(a, Action::Reserver(_))).cloned());
            v
        }
        Some(Frame::Poser { mode, .. }) if *mode != Mode::Restitue => poses_utiles(j, p, *mode, acts),
        Some(Frame::Bouclier { .. }) => acts.into_iter().take(1).collect(),
        Some(Frame::Bident { .. }) => vec![Action::Stop],
        Some(Frame::OuvrirAdv { .. }) if j.figs.iter().all(|f| f.owner == p) => acts.into_iter().take(1).collect(),
        _ => acts,
    }
}

pub struct Solveur {
    pub p: u8,
    pub tour: i32,
    pub noeuds: usize,
    pub limite: usize,
    memo: HashMap<u64, bool>,
}

impl Solveur {
    /// Le joueur dont c'est le tour peut-il gagner avant la fin de ce tour ?
    pub fn nouveau(j: &Jeu, limite: usize) -> Solveur {
        Solveur { p: j.joueur, tour: j.tour_n, noeuds: 0, limite, memo: HashMap::new() }
    }
    /// None : trop long à calculer.
    pub fn gagne(&mut self, j: &Jeu) -> Option<bool> {
        if j.fini() {
            return Some(j.gagnant == Some(self.p));
        }
        if j.tour_n != self.tour || !espoir(j, self.p) {
            return Some(false);
        }
        let k = cle(j);
        if let Some(&r) = self.memo.get(&k) {
            return Some(r);
        }
        self.noeuds += 1;
        if self.noeuds > self.limite {
            return None;
        }
        let moi = j.decideur() == Some(self.p);
        let mut r = !moi;
        for a in utiles(j, self.p) {
            let mut s = j.clone();
            s.jouer(&a);
            let g = self.gagne(&s)?;
            if g == moi {
                r = moi; // j'ai trouvé un coup gagnant ; ou l'adversaire (bouclier) a une parade
                break;
            }
        }
        self.memo.insert(k, r);
        Some(r)
    }
    /// Un coup qui garde la victoire (à appeler quand `gagne` a répondu oui).
    pub fn coup(&mut self, j: &Jeu) -> Option<Action> {
        for a in utiles(j, self.p) {
            let mut s = j.clone();
            s.jouer(&a);
            if self.gagne(&s) == Some(true) {
                return Some(a);
            }
        }
        None
    }
}

/// L'adversaire (dont c'est le tour) peut-il gagner tout de suite ?
pub fn menace(j: &Jeu, limite: usize) -> Option<bool> {
    Solveur::nouveau(j, limite).gagne(j)
}

/// Une façon de résoudre : les figures formées (avec leurs points), et les coups.
#[derive(Clone)]
pub struct Plan {
    pub figures: Vec<(u8, Vec<Cell>)>,
    pub coups: Vec<String>,
}

fn figures_de(j: &Jeu, a: &Action, figs: &mut Vec<(u8, Vec<Cell>)>) {
    let _ = j;
    if let Action::Former { nom, cases, .. } = a {
        let mut c = cases.clone();
        c.sort();
        figs.push((*nom, c));
        figs.sort();
    }
}

/// On ne garde que les plans minimaux : former une figure inutile en plus ne fait pas une nouvelle solution.
fn ajouter_plan(plans: &mut Vec<Plan>, figures: Vec<(u8, Vec<Cell>)>, coups: Vec<String>) {
    let inclus = |a: &Vec<(u8, Vec<Cell>)>, b: &Vec<(u8, Vec<Cell>)>| a.iter().all(|x| b.contains(x));
    for q in plans.iter_mut() {
        if inclus(&q.figures, &figures) {
            if q.figures.len() == figures.len() && coups.len() < q.coups.len() {
                q.coups = coups;
            }
            return;
        }
    }
    plans.retain(|q| !inclus(&figures, &q.figures));
    plans.push(Plan { figures, coups });
}

/// Toutes les façons (différentes par leurs figures) de gagner ce tour ; None si trop long ou plus de `max`.
pub fn plans_gagnants(j: &Jeu, limite: usize, max: usize) -> Option<Vec<Plan>> {
    let mut s = Solveur::nouveau(j, limite);
    if !s.gagne(j)? {
        return Some(vec![]);
    }
    let mut vus: HashSet<(u64, Vec<(u8, Vec<Cell>)>)> = HashSet::new();
    let mut plans: Vec<Plan> = vec![];
    let mut pile = vec![(j.clone(), vec![], vec![])];
    let mut n = 0;
    while let Some((x, figs, coups)) = pile.pop() {
        n += 1;
        if n > limite {
            return None;
        }
        if x.fini() {
            ajouter_plan(&mut plans, figs, coups);
            if plans.len() > max {
                return None;
            }
            continue;
        }
        for a in utiles(&x, s.p) {
            let mut y = x.clone();
            y.jouer(&a);
            if s.gagne(&y)? {
                let (mut f2, mut c2): (Vec<(u8, Vec<Cell>)>, Vec<String>) = (figs.clone(), coups.clone());
                figures_de(&x, &a, &mut f2);
                c2.push(x.texte_action(&a).trim_end().to_string());
                if vus.insert((cle(&y), f2.clone())) {
                    pile.push((y, f2, c2));
                }
            }
        }
    }
    Some(plans)
}

/// Toutes les façons de survivre : (nombre de fins de tour différentes, celles qui sauvent). None si trop long.
pub fn plans_survie(j: &Jeu, limite: usize, max: usize) -> Option<(usize, Vec<Plan>)> {
    let moi = j.joueur;
    let tour = j.tour_n;
    let mut vus: HashSet<u64> = HashSet::new();
    let mut plans: Vec<Plan> = vec![];
    let mut pile: Vec<(Jeu, Vec<(u8, Vec<Cell>)>, Vec<String>)> = vec![(j.clone(), vec![], vec![])];
    let (mut fins, mut travail) = (0, 0);
    let mut lignes: Vec<Vec<String>> = vec![]; // suites gagnantes déjà vues de l'adversaire : souvent encore bonnes
    while let Some((x, figs, coups)) = pile.pop() {
        if x.fini() {
            return None; // (on ne veut pas de partie qui finit pendant ce tour)
        }
        if x.tour_n != tour {
            fins += 1;
            let rejoue = |l: &Vec<String>| {
                let mut y = x.clone();
                for t in l {
                    match trouver(&y, t) {
                        Some(a) if y.joueur != moi && y.decideur() == Some(y.joueur) => y.jouer(&a),
                        _ => return false,
                    }
                }
                y.gagnant.is_some() && y.gagnant != Some(moi)
            };
            if let Some(k) = lignes.iter().position(rejoue) {
                let l = lignes.remove(k);
                lignes.insert(0, l);
                continue;
            }
            let mut s = Solveur::nouveau(&x, limite);
            let g = s.gagne(&x)?;
            travail += s.noeuds;
            if travail > limite * 10 {
                return None;
            }
            if g {
                // on retient sa suite gagnante
                let (mut y, mut l) = (x.clone(), vec![]);
                while !y.fini() && y.decideur() == Some(y.joueur) {
                    let Some(a) = s.coup(&y) else { break };
                    l.push(y.texte_action(&a).trim_end().to_string());
                    y.jouer(&a);
                }
                lignes.insert(0, l);
                lignes.truncate(12);
                continue;
            }
            // on distingue les sauvetages par les figures formées et les cases posées
            ajouter_plan(&mut plans, figs, coups);
            if plans.len() > max {
                return None;
            }
            continue;
        }
        if vus.len() > limite / 4 {
            return None;
        }
        for a in x.actions_legales() {
            let mut y = x.clone();
            y.jouer(&a);
            let (mut f2, mut c2) = (figs.clone(), coups.clone());
            figures_de(&x, &a, &mut f2);
            c2.push(x.texte_action(&a).trim_end().to_string());
            if vus.insert(cle(&y)) {
                pile.push((y, f2, c2));
            }
        }
    }
    Some((fins, plans))
}

// ---------------------------------------------------------------- générateur
fn tirer(r: &mut Alea, l: &[u8], n: usize) -> Vec<u8> {
    let mut v = l.to_vec();
    r.melanger(&mut v);
    v.dedup();
    v.truncate(n);
    v.sort();
    v.dedup();
    v
}

type Pris = HashMap<(i32, i32), (i8, bool)>;

fn enigme(but: But, taille: i32, poses: i32, decks: [Vec<u8>; 2], pris: &Pris) -> Enigme {
    let mut points: Vec<_> = pris.iter().map(|(&(a, b), &(o, f))| (a, b, o, f, false)).collect();
    points.sort();
    Enigme { id: 0, titre: "?".into(), but, niveau: 1, taille, poses, decks, points, resas: vec![], solutions: vec![] }
}

/// Une attaque construite à l'envers : on joue un tour au hasard (en formant des figures), puis on donne
/// d'avance au joueur les points qui manquent à un carré. Le problème a donc au moins une solution.
fn inventer_attaque(r: &mut Alea) -> Option<Enigme> {
    let taille = 8 + r.below(2) as i32;
    // peu de figures qui posent des points (sinon les solutions pullulent), et de quoi déloger l'adversaire
    let bases: [&[u8]; 9] = [
        &[ANGLE, REMPLACEMENT],
        &[ANGLE, DESTRUCTION_O],
        &[ANGLE, DESTRUCTION2],
        &[CHEVRON, REMPLACEMENT],
        &[CHEVRON, DESTRUCTION_O],
        &[TROIS_POINTS, REMPLACEMENT],
        &[TROIS_POINTS, DESTRUCTION_O],
        &[ANGLE, CHEVRON, DESTRUCTION_O],
        &[ANGLE, RASE],
    ];
    let mut deck = bases[r.below(bases.len())].to_vec();
    if r.below(3) == 0 {
        deck.extend(tirer(r, &[OUVERTURE, BORD, SACRIFICE_OUV, OUVERTURE_FIG], 1));
    }
    let poses = 1 + (r.below(3) == 0) as i32;
    let mut pris: Pris = HashMap::new();
    let (r0, c0) = (r.below(taille as usize - 3) as i32, r.below(taille as usize - 3) as i32);
    let zone = |r: &mut Alea| ((r0 - 1 + r.below(6) as i32).clamp(0, taille - 1), (c0 - 1 + r.below(6) as i32).clamp(0, taille - 1));
    for _ in 0..3 + r.below(3) {
        pris.insert(zone(r), (0, r.below(6) == 0));
    }
    for _ in 0..2 + r.below(5) {
        let x = zone(r);
        pris.entry(x).or_insert((1, r.below(3) == 0));
    }
    let depart = enigme(But::Gagner, taille, poses, [deck.clone(), vec![ANGLE]], &pris).jeu();
    for _ in 0..40 {
        let (mut j, mut figs) = (depart.clone(), 0);
        let mut g = 0;
        let mut avant = j.clone();
        while !j.fini() && j.tour_n == depart.tour_n && g < 60 {
            g += 1;
            let acts = j.actions_legales();
            let formes: Vec<&Action> = acts.iter().filter(|a| matches!(a, Action::Former { .. })).collect();
            let a = if !formes.is_empty() {
                figs += 1;
                formes[r.below(formes.len())].clone()
            } else if matches!(acts[0], Action::Poser(_)) {
                // près de la zone du carré
                let z: Vec<&Action> = acts.iter().filter(|a| if let Action::Poser(c) = a { let (x, y) = j.rc(*c); x >= r0 - 1 && x <= r0 + 4 && y >= c0 - 1 && y <= c0 + 4 } else { false }).collect();
                // de préférence sur une case d'où l'adversaire vient d'être délogé
                let libres: Vec<&Action> = acts.iter().filter(|a| matches!(a, Action::Poser(c) if depart.pts[*c as usize] == 1)).collect();
                if !libres.is_empty() && r.below(3) > 0 { libres[r.below(libres.len())].clone() } else if z.is_empty() { acts[r.below(acts.len())].clone() } else { z[r.below(z.len())].clone() }
            } else {
                // on vise les points de l'adversaire
                let v: Vec<&Action> = acts.iter().filter(|a| matches!(a, Action::Cibler(c) if j.pts[*c as usize] == 1)).collect();
                if v.is_empty() { acts[r.below(acts.len())].clone() } else { v[r.below(v.len())].clone() }
            };
            avant = j.clone();
            j.jouer(&a);
        }
        if figs < 2 || avant.rows != taille {
            continue;
        }
        // le carré le mieux rempli par des points gagnés pendant ce tour
        let mut best = (0, 0, 0, 0);
        for a in 0..=(taille - 4) {
            'w: for b in 0..=(taille - 4) {
                let mut neufs = 0;
                for &(x, y) in CONTOUR.iter() {
                    let i = ((a + x) * taille + b + y) as usize;
                    let mien = avant.pts[i] == 0 || avant.pts[i] == NEUTRE;
                    if !mien && (avant.pts[i] != AUCUN || avant.creux[i] > 0 || depart.pts[i] != AUCUN) {
                        continue 'w;
                    }
                    neufs += if !mien || depart.pts[i] == 0 { 0 } else if depart.pts[i] == 1 { 101 } else { 1 };
                }
                let neufs = (neufs % 100, neufs / 100);
                if neufs.0 + 2 * neufs.1 > best.3 {
                    best = (neufs.0, a, b, neufs.0 + 2 * neufs.1);
                }
            }
        }
        // il faut plusieurs figures (ou déloger l'adversaire), et presque tout ce dont on dispose
        let deloge = CONTOUR.iter().filter(|&&(x, y)| depart.pts[((best.1 + x) * taille + best.2 + y) as usize] == 1).count() as i32;
        if deloge == 0 || best.0 + 2 * deloge < poses + 4 || best.0 < portee(&depart, 0).0 - 2 {
            continue;
        }
        let mut p2 = pris.clone();
        for &(x, y) in CONTOUR.iter() {
            let i = ((best.1 + x) * taille + best.2 + y) as usize;
            if avant.pts[i] == AUCUN {
                p2.insert((best.1 + x, best.2 + y), (0, true));
            }
        }
        return Some(enigme(But::Gagner, taille, poses, [deck, vec![ANGLE]], &p2));
    }
    None
}

/// Une défense : l'adversaire menace deux carrés à la fois (ou sait enlever le point qui le bloque).
fn inventer_defense(r: &mut Alea) -> Option<Enigme> {
    let defense = [REMPLACEMENT, DESTRUCTION_O, DESTRUCTION2, RASE];
    let appui = [OUVERTURE, SACRIFICE_OUV, NEUTRE_FIG, BORD, OUVERTURE_FIG];
    let menaces = [ANGLE, REMPLACEMENT, NEUTRE_FIG, DESTRUCTION_O, CHEVRON];
    let taille = 8 + r.below(2) as i32;
    let (na, nb) = (1 + r.below(2), 1 + r.below(2));
    let mut moi = tirer(r, &defense, na);
    moi.extend(tirer(r, &appui, 1));
    let decks = [moi, tirer(r, &menaces, nb)];
    let mut pris: Pris = HashMap::new();
    let mut vides: Vec<(i32, i32)> = vec![];
    for _ in 0..2 {
        let (a, b) = (r.below(taille as usize - 3) as i32, r.below(taille as usize - 3) as i32);
        let mut l: Vec<(i32, i32)> = CONTOUR.iter().map(|&(x, y)| (a + x, b + y)).collect();
        r.melanger(&mut l);
        let m = 1 + r.below(2);
        vides.extend(l[..m].iter().cloned());
        for &x in &l[m..] {
            let f = r.below(10) < 7;
            pris.insert(x, (1, f));
        }
    }
    for x in &vides {
        pris.remove(x);
    }
    let mut miens = 0;
    for _ in 0..40 {
        let x = (r.below(taille as usize) as i32, r.below(taille as usize) as i32);
        if miens < 8 && !pris.contains_key(&x) && !vides.contains(&x) {
            pris.insert(x, (0, r.below(6) == 0));
            miens += 1;
        }
    }
    if r.below(3) == 0 {
        pris.insert(vides[0], (0, r.below(2) == 0));
    }
    Some(enigme(But::Survivre, taille, 1, decks, &pris))
}

/// perm enigmes gagner|survivre secondes graine : écrit les problèmes trouvés (à trier ensuite).
pub fn generer(but: But, secondes: f64, graine: u64, limite: usize) {
    let t0 = std::time::Instant::now();
    let mut r = Alea::new(graine * 7919 + 17);
    for _ in 0..10 {
        r.next();
    }
    let (mut essais, mut trouves) = (0u64, 0);
    let mut stats: std::collections::BTreeMap<(usize, usize), usize> = Default::default(); // (figures, plans) -> nombre
    while t0.elapsed().as_secs_f64() < secondes {
        essais += 1;
        let Some(mut e) = (if but == But::Gagner { inventer_attaque(&mut r) } else { inventer_defense(&mut r) }) else { continue };
        let j = e.jeu();
        if j.decideur() != Some(0) {
            continue;
        }
        let (plans, fins) = if but == But::Gagner {
            match plans_gagnants(&j, limite, 20) {
                Some(p) if !p.is_empty() => (p, 0),
                Some(_) => {
                    *stats.entry((98, 0)).or_insert(0) += 1;
                    continue;
                }
                None => {
                    if std::env::var("DEBUG").is_ok() { eprintln!("trop long {} poses {:?}", e.poses, e.decks[0].iter().map(|&x| NOMS[x as usize]).collect::<Vec<_>>()); }
                    *stats.entry((99, 0)).or_insert(0) += 1;
                    continue;
                }
            }
        } else {
            if espoir(&j, 0) {
                continue;
            }
            // il faut une vraie menace : l'adversaire gagne si je ne fais rien d'utile
            match plans_survie(&j, limite, 20) {
                Some((n, p)) if !p.is_empty() => (p, n),
                _ => continue,
            }
        };
        let figs = plans.iter().map(|p| p.figures.len()).min().unwrap();
        *stats.entry((figs, plans.len())).or_insert(0) += 1;
        if std::env::var("DEBUG").is_ok() { eprintln!("{} figures {} plans, poses {} {:?}", figs, plans.len(), e.poses, e.decks[0].iter().map(|&x| NOMS[x as usize]).collect::<Vec<_>>()); }
        if plans.len() > 4 {
            continue;
        }
        if figs < 1 || (but == But::Gagner && figs < 2 && plans.len() > 2) {
            continue;
        }
        trouves += 1;
        e.niveau = (if but == But::Gagner { (figs as u8 - 1).max(1) } else { figs as u8 }).min(3);
        let mut noms: Vec<&str> = plans[0].figures.iter().map(|f| NOMS[f.0 as usize]).collect();
        noms.sort();
        e.titre = format!("{} figures {} ; {} plan(s), deck {}, {} fins", figs, noms.join("+"), plans.len(), e.decks[0].len(), fins);
        e.solutions = plans.iter().map(|p| p.coups.clone()).collect();
        println!("{}", e.texte());
    }
    eprintln!("{} essais, {} problèmes ; (figures, plans) : {:?}", essais, trouves, stats);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque solution annoncée est jouée coup par coup, et doit vraiment résoudre le problème.
    #[test]
    fn toutes_les_solutions_sont_justes() {
        let l = lire(TEXTE);
        for e in &l {
            assert!(!e.solutions.is_empty(), "{} : pas de solution", e.titre);
            for s in &e.solutions {
                let mut j = e.jeu();
                for t in s {
                    let a = trouver(&j, t).unwrap_or_else(|| panic!("{} : coup impossible « {} »", e.titre, t));
                    j.jouer(&a);
                }
                match e.but {
                    But::Gagner => assert_eq!(j.gagnant, Some(0), "{}", e.titre),
                    But::Survivre => {
                        assert_eq!(j.joueur, 1, "{} : le tour doit être fini", e.titre);
                        assert_eq!(menace(&j, LIMITE), Some(false), "{}", e.titre);
                    }
                }
            }
        }
    }
}
