mod apprendre;
mod bot;
mod casse;
mod decks;
mod gabarits;
#[cfg(not(target_arch = "wasm32"))]
mod http;
mod jeu;
mod partie;
mod serveur;
mod temps;
mod tournoi;
use jeu::*;
use std::time::Instant;

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn nom_vers_id(n: &str) -> u8 {
    gabarits::NOMS.iter().position(|x| *x == n).expect("figure inconnue") as u8
}

fn hash_legal(j: &Jeu, acts: &[Action]) -> u64 {
    let mut v: Vec<String> = acts.iter().map(|a| j.texte_action(a)).collect();
    v.sort();
    fnv(&v.join("\n"))
}

/// Rejoue des parties écrites par outils/export_croise.py et compare chaque étape avec Python.
fn verifier(chemin: &str) {
    let txt = std::fs::read_to_string(chemin).expect("fichier");
    let mut j: Option<Jeu> = None;
    let (mut parties, mut etapes) = (0, 0u64);
    let mut ep = 0u64;
    let mut ligne_n = 0;
    for l in txt.lines() {
        ligne_n += 1;
        let (tag, reste) = l.split_at(2);
        match tag {
            "H " => {
                // H rows cols premier deck0 deck1
                let p: Vec<&str> = reste.split(' ').collect();
                let rows: i32 = p[0].parse().unwrap();
                let cols: i32 = p[1].parse().unwrap();
                let premier: u8 = p[2].parse().unwrap();
                let decks: Vec<Vec<u8>> = p[3..].iter().map(|d| d.split(',').map(nom_vers_id).collect()).collect();
                let mut rg = Regles::anciennes();
                rg.tours_max = Some(45);
                rg.premier_ferme = false; // la référence Python n'a pas cette règle
                rg.auto_passer = false;
                j = Some(Jeu::new(decks, rows, cols, rg, premier));
                parties += 1;
                ep = 0;
            }
            "T " => {
                let jj = j.as_ref().unwrap();
                let h: u64 = reste.parse().unwrap();
                let mien = fnv(&jj.texte_etat());
                if h != mien {
                    println!("DIFFERENCE d'état ligne {} (partie {}, étape {})\n{}", ligne_n, parties, ep, jj.texte_etat());
                    std::process::exit(1);
                }
            }
            "L " => {
                let jj = j.as_ref().unwrap();
                let h: u64 = reste.parse().unwrap();
                let acts = jj.actions_legales();
                if hash_legal(jj, &acts) != h {
                    let mut v: Vec<String> = acts.iter().map(|a| jj.texte_action(a)).collect();
                    v.sort();
                    println!("DIFFERENCE d'actions légales ligne {} (partie {}, étape {}) : {} actions\n{}\n--- état\n{}", ligne_n, parties, ep, v.len(), v.join("\n"), jj.texte_etat());
                    std::process::exit(1);
                }
            }
            "A " => {
                let jj = j.as_mut().unwrap();
                let acts = jj.actions_legales();
                let a = acts.iter().find(|a| jj.texte_action(a) == reste).unwrap_or_else(|| panic!("action introuvable : {}", reste)).clone();
                jj.jouer(&a);
                etapes += 1;
                ep += 1;
            }
            _ => {}
        }
    }
    println!("OK : {} parties, {} coups identiques à Python", parties, etapes);
}

struct Alea(u64);
impl Alea {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn bench(n: usize) {
    let deck: Vec<u8> = ["angle", "ligne", "resa_fig", "zigzag", "sacrifice_ouv"].iter().map(|s| nom_vers_id(s)).collect();
    let mut rng = Alea(88172645463325252);
    let t = Instant::now();
    let (mut coups, mut vict, mut nul) = (0u64, 0, 0);
    let mut r = Regles::default();
    r.tours_max = Some(60);
    for _ in 0..n {
        let mut j = Jeu::new(vec![deck.clone(), deck.clone()], 12, 12, r, 0);
        while !j.fini() {
            let acts = j.actions_legales();
            let a = acts[(rng.next() % acts.len() as u64) as usize].clone();
            j.jouer(&a);
            coups += 1;
        }
        if j.nul { nul += 1 } else { vict += 1 }
    }
    let s = t.elapsed().as_secs_f64();
    println!("{} parties aléatoires en {:.2} s ({:.1} ms par partie, {:.0} coups/s) ; victoires {} nulles {}", n, s, s * 1000.0 / n as f64, coups as f64 / s, vict, nul);
}

/// Dans le navigateur : la page écrit sa demande dans le tampon, appelle `perm_api`, puis lit la réponse.
#[cfg(target_arch = "wasm32")]
mod navigateur {
    use std::sync::{Mutex, OnceLock};
    static TAMPON: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    static CTX: OnceLock<crate::serveur::Contexte> = OnceLock::new();
    #[no_mangle]
    pub extern "C" fn perm_reserver(n: usize) -> *mut u8 {
        let mut t = TAMPON.lock().unwrap();
        t.clear();
        t.resize(n, 0);
        t.as_mut_ptr()
    }
    #[no_mangle]
    pub extern "C" fn perm_api() -> usize {
        let t = String::from_utf8_lossy(&TAMPON.lock().unwrap()).to_string();
        let r = crate::serveur::demande_locale(CTX.get_or_init(crate::serveur::Contexte::local), &t);
        let mut t = TAMPON.lock().unwrap();
        *t = r.into_bytes();
        t.len()
    }
    #[no_mangle]
    pub extern "C" fn perm_reponse() -> *const u8 {
        TAMPON.lock().unwrap().as_ptr()
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    // en cas de plantage, on garde la fenêtre ouverte pour lire le message
    std::panic::set_hook(Box::new(|info| {
        println!("ERREUR INTERNE : {}", info);
        serveur::attendre_entree();
    }));
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("verifier") => verifier(&args[2]),
        Some("bench") => bench(args.get(2).map(|s| s.parse().unwrap()).unwrap_or(200)),
        Some("serveur") => {
            // perm serveur [port] [reseau]   (reseau : autorise aussi les autres appareils du Wi-Fi)
            let port = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8000);
            http::lancer(port, args.iter().any(|a| a == "reseau"));
        }
        Some("importer") => serveur::importer(args.get(2).map(|s| s.as_str()).unwrap_or("toutes-les-parties.txt"), args.get(3).map(|s| s.as_str()).unwrap_or("parties")),
        Some("poids") => bot::ecrire_poids(args.get(2).map(|s| s.as_str()).unwrap_or("poids_defaut.txt"), &bot::poids_defaut()),
        Some("match") => {
            // perm match poidsA|- poidsB|- n profA profB [optionsA] [optionsB]     options : sr=1,kp=6,mf=200,ks=8
            let w = |i: usize| args.get(i).filter(|x| x.as_str() != "-").and_then(|f| bot::lire_poids(f)).unwrap_or_else(bot::poids_defaut);
            let n = args.get(4).map(|s| s.parse().unwrap()).unwrap_or(40);
            let pa = args.get(5).map(|s| s.parse().unwrap()).unwrap_or(1);
            let pb = args.get(6).map(|s| s.parse().unwrap()).unwrap_or(1);
            let oa = args.get(7).map(|s| s.as_str()).unwrap_or("");
            let ob = args.get(8).map(|s| s.as_str()).unwrap_or("");
            tournoi::match_poids(tournoi::Reglage::nouveau(w(2), pa).options(oa), tournoi::Reglage::nouveau(w(3), pb).options(ob), n);
        }
        Some("regler") => {
            // perm regler secondes poids_sortie [poids_depart|-] [prof] [options]
            let sec: f64 = args[2].parse().unwrap();
            let sortie = args.get(3).map(|s| s.as_str()).unwrap_or("poids_regles.txt");
            let w = args.get(4).filter(|x| x.as_str() != "-").and_then(|f| bot::lire_poids(f)).unwrap_or_else(bot::poids_defaut);
            let prof = args.get(5).map(|s| s.parse().unwrap()).unwrap_or(1);
            let opt = args.get(6).map(|s| s.as_str()).unwrap_or("");
            tournoi::regler(tournoi::Reglage::nouveau(w, prof).options(opt), sec, sortie, 60, 240);
        }
        Some("apprendre") => {
            // perm apprendre dossier [poids_entree|-] [poids_sortie] [epoques]
            let entree = args.get(3).filter(|x| x.as_str() != "-").map(|s| s.as_str());
            let sortie = args.get(4).map(|s| s.as_str()).unwrap_or("poids.txt");
            let ep = args.get(5).map(|s| s.parse().unwrap()).unwrap_or(300);
            print!("{}", apprendre::apprendre(&args[2], entree, sortie, ep));
        }
        Some("fabriquer") => {
            // perm fabriquer n dossier [poids|-] [prof] [h]
            let w = args.get(4).filter(|x| x.as_str() != "-").and_then(|f| bot::lire_poids(f)).unwrap_or_else(bot::poids_defaut);
            let prof = args.get(5).map(|s| s.parse().unwrap()).unwrap_or(1);
            tournoi::fabriquer(args[2].parse().unwrap(), &args[3], w, prof, args.get(6).map(|s| s == "h").unwrap_or(false));
        }
        Some("enigmes") => {
            // perm enigmes gagner|survivre secondes graine   (cherche de nouveaux casse-têtes)
            let but = if args[2] == "gagner" { casse::But::Gagner } else { casse::But::Survivre };
            casse::generer(but, args[3].parse().unwrap(), args.get(4).map(|s| s.parse().unwrap()).unwrap_or(1), args.get(5).map(|s| s.parse().unwrap()).unwrap_or(30_000));
        }
        Some("mesurer") => {
            // perm mesurer n sortie [graine] [fichier_de_decks|-] [prof]   (force des decks)
            let decks = args.get(5).filter(|x| x.as_str() != "-").map(|f| {
                std::fs::read_to_string(f).unwrap().lines().filter(|l| !l.trim().is_empty()).map(|l| l.trim().split(',').map(nom_vers_id).collect()).collect()
            });
            tournoi::mesurer(args[2].parse().unwrap(), &args[3], args.get(4).map(|s| s.parse().unwrap()).unwrap_or(1), decks, args.get(6).map(|s| s.parse().unwrap()).unwrap_or(1));
        }
        None => http::lancer(8000, false), // double-clic : on lance directement l'interface
        _ => println!("usage : perm serveur [port] [reseau] | perm importer fichier [dossier] | perm bench [n] | perm match A B n | perm apprendre dossier | perm verifier fichier"),
    }
}
