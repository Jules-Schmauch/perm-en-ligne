//! Matchs entre deux bots, réglage des poids par auto-jeu, fabrication de parties.

use crate::bot::*;
use crate::jeu::*;
use crate::partie::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub const DECKS: [[&str; 5]; 8] = [
    ["angle", "ligne", "resa_fig", "zigzag", "sacrifice_ouv"],
    ["angle", "ouverture", "remplacement", "bouclier", "niveau"],
    ["ligne", "spirale", "destruction2", "trois_points", "resa_fig"],
    ["angle", "zigzag", "sacrifice5", "rase", "destruction_o"],
    ["angle", "ligne", "neutre", "resa_fig", "niveau"],
    ["angle", "zigzag", "remplacement", "resa_fig", "trois_points"],
    ["angle", "diagonale", "spirale", "rase", "resa_fig"],
    ["bident", "ouverture_fig", "ligne", "ascension", "angle"],
];

/// Les premiers decks sont fixes, les suivants tirés au sort (toujours le même pour un numéro donné).
pub fn deck(i: usize) -> Vec<u8> {
    if i < DECKS.len() {
        return DECKS[i].iter().map(|n| id_figure(n).unwrap()).collect();
    }
    let mut tous: Vec<u8> = (0..crate::gabarits::NOMS.len() as u8).collect();
    let mut r = Alea::new(i as u64 + 77);
    for _ in 0..5 {
        r.next();
    }
    r.melanger(&mut tous);
    tous.truncate(5);
    tous
}

/// Réglages d'un bot : « poids:fichier|- ; prof ; options » (voir `fabriquer_bot`).
#[derive(Clone)]
pub struct Reglage {
    pub w: Vec<f64>,
    pub prof: u32,
    pub sous_rech: bool,
    pub k_poser: Option<usize>,
    pub max_formes: Option<usize>,
    pub k_sous: Option<usize>,
    pub ancien: bool,
}

impl Reglage {
    pub fn nouveau(w: Vec<f64>, prof: u32) -> Reglage {
        Reglage { w, prof, sous_rech: false, k_poser: None, max_formes: None, k_sous: None, ancien: false }
    }
    /// options de la forme "sr=1,kp=6,mf=200,ks=8,ancien=1" (ancien : stratégie d'avant le 31 décembre 2026)
    pub fn options(mut self, s: &str) -> Reglage {
        for kv in s.split(',').filter(|x| !x.is_empty()) {
            if let Some((k, v)) = kv.split_once('=') {
                match k {
                    "sr" => self.sous_rech = v == "1",
                    "kp" => self.k_poser = v.parse().ok(),
                    "mf" => self.max_formes = v.parse().ok(),
                    "ks" => self.k_sous = v.parse().ok(),
                    "ancien" => self.ancien = v == "1",
                    _ => eprintln!("option inconnue : {}", k),
                }
            }
        }
        self
    }
    pub fn bot(&self, graine: u64) -> Bot {
        let mut b = Bot::new(self.w.clone(), self.prof, graine);
        b.sous_rech = self.sous_rech;
        if let Some(k) = self.k_poser {
            b.k_poser = k;
        }
        if let Some(m) = self.max_formes {
            b.max_formes = m;
        }
        if let Some(k) = self.k_sous {
            b.k_sous = k;
        }
        if self.ancien {
            b = b.ancien();
        }
        b
    }
}

pub struct Issue {
    pub gagnant: Option<u8>,
    pub tours: i32,
    pub contour: [f64; 2],
}

/// Joue une partie ; enregistre si `journal` est fourni.
pub fn jouer(a: &mut Bot, b: &mut Bot, deck_i: usize, premier: u8, tours_max: i32, journal: Option<&mut String>, humain: bool) -> Issue {
    let d = deck(deck_i);
    jouer_decks(a, b, [d.clone(), d], deck_i, premier, tours_max, journal, humain)
}

/// Comme `jouer`, avec un deck par joueur.
pub fn jouer_decks(a: &mut Bot, b: &mut Bot, d: [Vec<u8>; 2], deck_i: usize, premier: u8, tours_max: i32, journal: Option<&mut String>, humain: bool) -> Issue {
    let mut r = Regles::default();
    r.tours_max = Some(tours_max);
    let mut j = Jeu::new(d.to_vec(), 12, 12, r, premier);
    let mut log = journal;
    if let Some(l) = log.as_deref_mut() {
        l.push_str(&entete(12, 12, premier, &d, &["bot", "bot"], true, true, VERSION, &[0, 0]));
    }
    // premier point de chacun au hasard : sinon les bots rejouent toujours les mêmes parties
    let mut hasard = Alea::new(deck_i as u64 * 31 + 7);
    let mut poses = [false; 2];
    while !j.fini() {
        let p = j.decideur().unwrap();
        let acts = if poses[p as usize] { vec![] } else { j.actions_legales() };
        let act = if !acts.is_empty() && matches!(acts[0], Action::Poser(_)) {
            poses[p as usize] = true;
            acts[hasard.below(acts.len())].clone()
        } else if p == 0 { a.choisir(&j) } else { b.choisir(&j) };
        if let Some(l) = log.as_deref_mut() {
            l.push_str(&format!("C {} {} {}\n", p, if humain { "h" } else { "b" }, j.texte_action(&act)));
        }
        j.jouer(&act);
    }
    if let Some(l) = log.as_deref_mut() {
        l.push_str(&match j.gagnant {
            Some(g) => format!("F gagnant:{}\n", g),
            None => "F nulle\n".to_string(),
        });
    }
    Issue { gagnant: j.gagnant, tours: j.tour_n, contour: [meilleur_contour(&j, 0), meilleur_contour(&j, 1)] }
}

/// Score de A dans [0,1] : victoire 1 (un peu plus si elle est rapide), défaite 0 (un peu plus si elle est tardive),
/// nulle autour de 0,5 selon l'avance de contour à la fin de la partie.
pub fn score_a(i: &Issue, a_est: u8, tours_max: i32) -> f64 {
    let vitesse = 1.0 - (i.tours as f64 / tours_max as f64).min(1.0);
    match i.gagnant {
        Some(g) if g == a_est => 0.9 + 0.1 * vitesse,
        Some(_) => 0.1 * (1.0 - vitesse),
        None => {
            let d = i.contour[a_est as usize] - i.contour[1 - a_est as usize];
            0.5 + 0.3 * (d / 3.0).tanh()
        }
    }
}

pub struct Bilan {
    pub a: usize,
    pub b: usize,
    pub nulles: usize,
    pub n: usize,
    pub moyenne: f64,
    pub erreur: f64,
    pub tours: f64,
}

impl Bilan {
    pub fn texte(&self) -> String {
        format!(
            "A gagne {}, B gagne {}, nulles {} sur {} parties | score continu de A : {:.3} ± {:.3} (50 % = égalité) | {:.1} tours en moyenne",
            self.a, self.b, self.nulles, self.n, self.moyenne, 1.96 * self.erreur, self.tours
        )
    }
    /// A est-il meilleur avec ~95 % de confiance ?
    pub fn a_meilleur(&self) -> bool {
        self.moyenne - 1.96 * self.erreur > 0.5
    }
}

pub fn duel(ra: &Reglage, rb: &Reglage, n: usize, decalage: usize) -> Bilan {
    let nb_fils = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2).min(16);
    let res = Mutex::new((0usize, 0usize, 0usize, Vec::<f64>::new(), 0i64));
    let compteur = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..nb_fils {
            s.spawn(|| loop {
                let k = compteur.fetch_add(1, Ordering::SeqCst);
                if k >= n {
                    break;
                }
                let i = k + decalage;
                let a_est = (i % 2) as u8;
                let premier = ((i / 2) % 2) as u8;
                let mut ba = ra.bot(1000 + i as u64);
                let mut bb = rb.bot(5000 + i as u64);
                let out = if a_est == 0 {
                    jouer(&mut ba, &mut bb, i / 4, premier, 60, None, false)
                } else {
                    jouer(&mut bb, &mut ba, i / 4, premier, 60, None, false)
                };
                let sc = score_a(&out, a_est, 60);
                let mut r = res.lock().unwrap();
                match out.gagnant {
                    Some(g) if g == a_est => r.0 += 1,
                    Some(_) => r.1 += 1,
                    None => r.2 += 1,
                }
                r.3.push(sc);
                r.4 += out.tours as i64;
            });
        }
    });
    let r = res.lock().unwrap();
    let moy = r.3.iter().sum::<f64>() / n as f64;
    let var = r.3.iter().map(|x| (x - moy).powi(2)).sum::<f64>() / (n.max(2) - 1) as f64;
    Bilan { a: r.0, b: r.1, nulles: r.2, n, moyenne: moy, erreur: (var / n as f64).sqrt(), tours: r.4 as f64 / n as f64 }
}

pub fn match_poids(ra: Reglage, rb: Reglage, n: usize) {
    let t0 = std::time::Instant::now();
    let b = duel(&ra, &rb, n, 0);
    println!("{} | {:.1} s", b.texte(), t0.elapsed().as_secs_f64());
}

/// Réglage par auto-jeu : on perturbe les poids, on garde ce qui bat nettement le champion.
pub fn regler(depart: Reglage, secondes: f64, sortie: &str, n_tri: usize, n_valid: usize) {
    let t0 = std::time::Instant::now();
    let mut champion = depart.clone();
    let mut rng = Alea::new(2024);
    let echelle: Vec<f64> = champion.w.iter().map(|x| (0.3 * x.abs()).max(0.5)).collect();
    let mut gen = 0;
    let mut adoptes = 0;
    while t0.elapsed().as_secs_f64() < secondes {
        gen += 1;
        // 6 variantes du champion ; on garde la meilleure d'un premier tri rapide
        let mut meilleur: Option<(f64, Reglage)> = None;
        for _ in 0..6 {
            let mut c = champion.clone();
            for _ in 0..4 {
                let k = rng.below(NF);
                let g = (rng.next() % 2000) as f64 / 1000.0 - 1.0 + (rng.next() % 2000) as f64 / 1000.0 - 1.0; // ~ gaussienne
                c.w[k] += 0.5 * g * echelle[k];
            }
            let b = duel(&c, &champion, n_tri, gen * 1000);
            if meilleur.as_ref().map_or(true, |m| b.moyenne > m.0) {
                meilleur = Some((b.moyenne, c));
            }
            if t0.elapsed().as_secs_f64() > secondes {
                break;
            }
        }
        if let Some((m, c)) = meilleur {
            if m > 0.5 {
                let v = duel(&c, &champion, n_valid, 500_000 + gen * 1000);
                println!("génération {} : meilleur du tri {:.3}, validation {} ", gen, m, v.texte());
                if v.a_meilleur() {
                    champion = c;
                    adoptes += 1;
                    ecrire_poids(sortie, &champion.w);
                    println!("   -> adopté ({} au total)", adoptes);
                }
            }
        }
    }
    ecrire_poids(sortie, &champion.w);
    println!("{} générations, {} adoptions, poids dans {}", gen, adoptes, sortie);
}

pub fn fabriquer(n: usize, dossier: &str, w: Vec<f64>, prof: u32, humain: bool) {
    std::fs::create_dir_all(dossier).unwrap();
    for i in 0..n {
        let r = Reglage::nouveau(w.clone(), prof);
        let (mut a, mut b) = (r.bot(70 + i as u64), r.bot(9000 + i as u64));
        let mut l = String::new();
        let o = jouer(&mut a, &mut b, i, (i % 2) as u8, 60, Some(&mut l), humain);
        std::fs::write(format!("{}/auto-{:04}.txt", dossier, i), l).unwrap();
        println!("partie {} : {:?} en {} tours", i, o.gagnant, o.tours);
    }
}

/// Mesure la force des decks : des bots de même niveau s'affrontent avec des decks différents.
/// `decks` : un deck par ligne (sinon, decks tirés au sort). Une ligne par partie : deckA deckB score_de_A.
pub fn mesurer(n: usize, sortie: &str, graine: u64, decks: Option<Vec<Vec<u8>>>, prof: u32) {
    use std::io::Write;
    let nb_fils = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2).min(16);
    let f = Mutex::new(std::fs::OpenOptions::new().append(true).create(true).open(sortie).unwrap());
    let compteur = AtomicUsize::new(0);
    let reg = Reglage::nouveau(poids_defaut(), prof);
    let txt = |d: &[u8]| d.iter().map(|&i| crate::gabarits::NOMS[i as usize]).collect::<Vec<_>>().join(",");
    std::thread::scope(|s| {
        for _ in 0..nb_fils {
            s.spawn(|| loop {
                let i = compteur.fetch_add(1, Ordering::SeqCst);
                if i >= n {
                    break;
                }
                let mut r = Alea::new(graine.wrapping_mul(1_000_003) + i as u64 * 7919 + 13);
                for _ in 0..8 {
                    r.next();
                }
                let (da, db) = match &decks {
                    Some(l) => {
                        let a = r.below(l.len());
                        let b = (a + 1 + r.below(l.len() - 1)) % l.len();
                        (l[a].clone(), l[b].clone())
                    }
                    None => (deck(r.below(1 << 30) + 100), deck(r.below(1 << 30) + 100)),
                };
                let (mut ba, mut bb) = (reg.bot(r.next()), reg.bot(r.next()));
                let o = jouer_decks(&mut ba, &mut bb, [da.clone(), db.clone()], r.below(1 << 30), (i % 2) as u8, 60, None, false);
                let l = format!("{} {} {:.4} {}\n", txt(&da), txt(&db), score_a(&o, 0, 60), o.gagnant.map(|g| g as i32).unwrap_or(-1));
                let _ = f.lock().unwrap().write_all(l.as_bytes());
            });
        }
    });
}
