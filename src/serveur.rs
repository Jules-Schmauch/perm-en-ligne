//! Serveur : sert l'interface (index.html) et une petite API JSON. Aucune dépendance externe.
//!
//! Chaque partie vit dans une « salle » (code de 5 lettres). Une salle a deux sièges ; chaque siège est
//! tenu par un humain (qui prouve son identité avec un jeton secret) ou par le bot. Trois façons de jouer :
//!   - contre le bot ;
//!   - à deux sur le même écran (un seul jeton pour les deux sièges) ;
//!   - contre un ami en ligne : l'ami rejoint avec le code, chacun choisit son deck, puis la partie démarre.
//! Les navigateurs interrogent régulièrement /api/etat (qui répond « inchangé » s'il n'y a rien de neuf).

use crate::apprendre;
use crate::bot::*;
use crate::gabarits::{gab, NOMS};
use crate::jeu::*;
use crate::partie::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const INDEX: &str = include_str!("index.html");
const DOSSIER: &str = "parties";
const FICHIER_POIDS: &str = "poids.txt";
const MAX_SALLES: usize = 300;
const NB_COULEURS: u8 = 10;
/// Temps laissé entre deux actions du bot, pour qu'on puisse suivre ce qu'il fait.
const PAUSE_BOT: Duration = Duration::from_millis(500);

// ------------------------------------------------------------------ structures
struct Etat {
    jeu: Jeu,
    bots: Vec<Bot>,
    journal: Vec<(u8, i32, String)>,
    derniers: [Vec<(i32, i32)>; 2],     // coordonnées depuis l'origine : elles restent justes si le plateau change de taille
    dernier_tour: [i32; 2],
    fichier: String,
    fin_ecrite: bool,
    decks: Vec<Vec<u8>>,
    abandon: bool,
    initial: Jeu,                       // état de départ : sert à rejouer la partie pour annuler un coup
    histo: Vec<(u8, Action, bool)>,      // (joueur, action, humain)
}

struct Salle {
    code: String,
    jetons: [String; 2], // vide = siège pas encore pris ; les deux égaux = même écran
    pseudos: [String; 2],
    bot: [bool; 2],
    presents: [bool; 2],
    prets: [bool; 2],
    decks: [Option<Vec<u8>>; 2],
    taille: i32,
    premier: Option<u8>, // None = au hasard
    prof: u32,
    appris: bool,
    version: u64,
    etat: Option<Etat>,
    activite: Instant,
    vu: [Option<Instant>; 2],
    dernier_premier: Option<u8>,
    pf: bool, // règle du premier point fermé
    nb_manches: u32,
    niv: [i32; 2],  // niveau de départ (décans) de chaque siège
    pilote: bool,   // un fil fait déjà jouer le bot
    partie: u64,    // change quand la partie est refaite, annulée ou abandonnée : le coup que prépare le bot ne vaut plus
    coul: [u8; 2],  // couleur choisie (indice de palette) de chaque siège
}

struct Contexte {
    salles: Mutex<HashMap<String, Arc<Mutex<Salle>>>>,
    nuage: bool,
    cle_admin: Option<String>,
    prof_max: u32,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------ utilitaires
static COMPTEUR: AtomicU64 = AtomicU64::new(1);

fn alea_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    h.write_u128(t);
    h.write_u64(COMPTEUR.fetch_add(1, Ordering::Relaxed));
    h.finish()
}

fn jeton_neuf() -> String {
    format!("{:016x}{:016x}", alea_u64(), alea_u64())
}

fn code_neuf(existants: &HashMap<String, Arc<Mutex<Salle>>>) -> String {
    const L: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    loop {
        let mut v = alea_u64();
        let mut s = String::new();
        for _ in 0..5 {
            s.push(L[(v % L.len() as u64) as usize] as char);
            v /= L.len() as u64;
        }
        if !existants.contains_key(&s) {
            return s;
        }
    }
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' | '\t' => o.push(' '),
            c if (c as u32) < 32 => {}
            c => o.push(c),
        }
    }
    o
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o: Vec<u8> = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                o.push(v);
                i += 3;
                continue;
            }
        }
        o.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&o).to_string()
}

fn formulaire(corps: &str) -> HashMap<String, String> {
    corps
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

fn pseudo_propre(s: &str, defaut: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control()).take(24).collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        defaut.to_string()
    } else {
        t
    }
}

fn etiquette(j: &Jeu, c: Cell) -> String {
    let (r, k) = j.rc(c);
    let lettre = |x: i32| (b'A' + x as u8) as char;
    if k < 26 {
        format!("{}{}", lettre(k), r + 1)
    } else {
        format!("{}{}{}", lettre(k / 26 - 1), lettre(k % 26), r + 1) // AA, AB… comme dans un tableur
    }
}

fn libelle(j: &Jeu, a: &Action) -> String {
    match a {
        Action::Poser(c) => format!("pose un point en {}", etiquette(j, *c)),
        Action::Former { nom, cases, .. } => {
            format!("forme {} ({})", NOMS[*nom as usize], cases.iter().map(|&c| etiquette(j, c)).collect::<Vec<_>>().join(" "))
        }
        Action::Passer => "termine sa phase tactique".to_string(),
        Action::Reserver(c) => format!("réserve {}", etiquette(j, *c)),
        Action::Annuler(c) => format!("annule la réservation en {}", etiquette(j, *c)),
        Action::Cibler(c) => format!("vise {}", etiquette(j, *c)),
        Action::Ouvrir(c, p) => format!("ouvre {} (joueur {})", etiquette(j, *c), p + 1),
        Action::Sacrifier(c) => format!("sacrifie {}", etiquette(j, *c)),
        Action::Bouclier(c) => format!("pose un bouclier en {}", etiquette(j, *c)),
        Action::Figure(id) => {
            let verbe = if matches!(j.pile.last(), Some(Frame::CiblerOuvrir { .. })) { "ouvre" } else { "protège" };
            match j.figs.iter().find(|f| f.id == *id) {
                Some(f) => format!("{} la figure {} ({})", verbe, NOMS[f.nom as usize], f.cases.iter().map(|&c| etiquette(j, c)).collect::<Vec<_>>().join(" ")),
                None => format!("{} une figure", verbe),
            }
        }
        Action::Debloquer(_) => "débloque et réserve une case hors du plateau".to_string(),
        Action::Stop => "s'arrête".to_string(),
        Action::Utiliser => "utilise son bouclier".to_string(),
        Action::Garder => "garde son bouclier".to_string(),
        Action::Disloquer => "disloque la figure".to_string(),
        Action::Pointille => "garde la figure en pointillés".to_string(),
    }
}

fn cellules(a: &Action) -> Vec<Cell> {
    match a {
        Action::Poser(c) | Action::Reserver(c) | Action::Annuler(c) | Action::Cibler(c) | Action::Sacrifier(c) | Action::Bouclier(c) | Action::Debloquer(c) => vec![*c],
        Action::Ouvrir(c, _) => vec![*c],
        Action::Former { cases, .. } => cases.clone(),
        _ => vec![],
    }
}

fn titre(j: &Jeu) -> String {
    match j.pile.last() {
        Some(Frame::Poser { n, mode, .. }) => match mode {
            Mode::Formation => format!("Placez vos points ({} à poser)", n),
            Mode::Extra | Mode::ExtraClose => format!("Posez {} point(s) supplémentaire(s)", n),
            Mode::Neutre => "Posez le point neutre".to_string(),
            Mode::Restitue => format!("Replacez {} point(s) : ils gardent leur état (fermé / bouclier)", n),
        },
        Some(Frame::Tactique(_)) => "Phase tactique : formez une figure ou passez".to_string(),
        Some(Frame::Reserver { n, ligne, .. }) => format!("Réservez {} case(s){} — ou annulez une réservation adverse", n, if *ligne { " (réservations en ligne)" } else { "" }),
        Some(Frame::Detruire { n, .. }) => format!("Choisissez un point à détruire ({} restant(s))", n),
        Some(Frame::OuvrirPropres { mx, cnt, .. }) => format!("Ouvrez de vos points ({} sur {} au plus) ou arrêtez", cnt, mx),
        Some(Frame::OuvrirAdv { k, .. }) => format!("Ouvrez {} point(s) de l'adversaire", k),
        Some(Frame::OuvrirN { n, .. }) => format!("Ouvrez {} point(s), à qui vous voulez", n),
        Some(Frame::Sacrifier { n, .. }) => format!("Sacrifiez {} de vos points", n),
        Some(Frame::Bouclier { n, .. }) => format!("Posez {} bouclier(s)", n),
        Some(Frame::CiblerFig { .. }) => "Choisissez la figure à protéger".to_string(),
        Some(Frame::CiblerOuvrir { .. }) => "Choisissez la figure dont tous les points seront ouverts".to_string(),
        Some(Frame::Debloquer { n, .. }) => format!("Débloquez {} case(s) grisée(s) : elles vous seront réservées", n),
        Some(Frame::Bident { .. }) => "Bident : mettez un bouclier sur un point, ou réservez une case".to_string(),
        Some(Frame::Disloc { c, .. }) => format!("Le point {} est ouvert : disloquer la figure, ou la garder en pointillés ?", etiquette(j, *c)),
        Some(Frame::Reaction { .. }) => "Un effet vise un de vos points protégés : utiliser le bouclier ?".to_string(),
        _ => String::new(),
    }
}

fn liste_cases(v: &[Cell]) -> String {
    format!("[{}]", v.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(","))
}

fn est_poly(nom: u8) -> bool {
    matches!(NOMS[nom as usize], "remplacement" | "destruction2")
}

/// Les cases d'une figure dans l'ordre où ses points sont reliés (le moteur les garde triées).
fn ordre_figure(j: &Jeu, f: &Fig) -> Vec<Cell> {
    let mut cible = f.cases.clone();
    cible.sort();
    if f.nom == LIGNE || f.nom == DIAGONALE || cible.len() < 2 {
        return cible;
    }
    let mut cr = f.creux.clone();
    cr.sort();
    for g in gab(f.nom as usize, j.regles.version()).iter() {
        if g.pts.len() != cible.len() {
            continue;
        }
        let (r0, c0) = g.pts[0];
        for &c in &cible {
            let (r, k) = j.rc(c);
            let (tr, tc) = (r - r0, k - c0);
            let mut cs: Vec<Cell> = vec![];
            let mut ok = true;
            for &(a, b) in g.pts.iter() {
                let (x, y) = (a + tr, b + tc);
                if !j.dans(x, y) {
                    ok = false;
                    break;
                }
                cs.push(j.cell(x, y));
            }
            if !ok {
                continue;
            }
            let mut s = cs.clone();
            s.sort();
            if s != cible {
                continue;
            }
            let mut h: Vec<Cell> = vec![];
            for &(a, b) in g.creux.iter() {
                let (x, y) = (a + tr, b + tc);
                if !j.dans(x, y) {
                    ok = false;
                    break;
                }
                h.push(j.cell(x, y));
            }
            if !ok {
                continue;
            }
            h.sort();
            if h != cr {
                continue;
            }
            return cs;
        }
    }
    cible
}

/// Formes de toutes les figures, pour l'aide-mémoire : lignes/colonnes relatives, dans l'ordre de liaison.
fn json_figures() -> String {
    let mut v: Vec<String> = vec![];
    for (i, nom) in NOMS.iter().enumerate() {
        let (pts, creux, cible, variable): (Vec<(i32, i32)>, Vec<(i32, i32)>, Option<(i32, i32)>, bool) = match *nom {
            "ligne" => (vec![(0, 0), (0, 1), (0, 2)], vec![], None, true),
            "diagonale" => (vec![(0, 0), (1, 1), (2, 2)], vec![], None, true),
            "neutre" => (vec![(0, 0)], vec![], None, false),
            "spirale" => {
                let g = gab(i, 3).iter().find(|g| g.n == 6).or(gab(i, 3).first());
                match g {
                    Some(g) => (g.pts.to_vec(), g.creux.to_vec(), g.cible, true),
                    None => (vec![(0, 0)], vec![], None, true),
                }
            }
            _ => match gab(i, 3).first() {
                Some(g) => (g.pts.to_vec(), g.creux.to_vec(), g.cible, false),
                None => (vec![(0, 0)], vec![], None, false),
            },
        };
        let p: Vec<String> = pts.iter().map(|(r, c)| format!("[{},{}]", r, c)).collect();
        let h: Vec<String> = creux.iter().map(|(r, c)| format!("[{},{}]", r, c)).collect();
        let cb = cible.map(|(r, c)| format!("[{},{}]", r, c)).unwrap_or("null".into());
        v.push(format!(
            "{{\"nom\":\"{}\",\"pts\":[{}],\"creux\":[{}],\"cible\":{},\"poly\":{},\"variable\":{}}}",
            nom,
            p.join(","),
            h.join(","),
            cb,
            est_poly(i as u8),
            variable
        ));
    }
    format!("[{}]", v.join(","))
}

fn moi_json(moi: &[u8]) -> String {
    format!("[{}]", moi.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(","))
}

fn json_debut(s: &Salle, moi: &[u8], ctx: &Contexte) -> String {
    let noms: Vec<String> = NOMS.iter().map(|n| format!("\"{}\"", n)).collect();
    let (nb, appris) = if ctx.nuage { (0, false) } else { (compter_parties(), lire_poids(FICHIER_POIDS).is_some()) };
    let co: Vec<String> = (0..2).map(|i| (s.vu[i].map(|t| t.elapsed().as_secs() < 8).unwrap_or(false) || s.bot[i]).to_string()).collect();
    let b2 = |a: &[bool; 2]| format!("[{},{}]", a[0], a[1]);
    format!(
        "\"salle\":\"{}\",\"moi\":{},\"pseudos\":[\"{}\",\"{}\"],\"sieges\":[\"{}\",\"{}\"],\"modes\":[\"{}\",\"{}\"],\"presents\":{},\"prets\":{},\"co\":[{}],\"version\":{},\"nuage\":{},\"nb_parties\":{},\"poids_appris\":{},\"noms\":[{}],",
        s.code,
        moi_json(moi),
        esc(&s.pseudos[0]),
        esc(&s.pseudos[1]),
        if s.bot[0] { "bot" } else { "humain" },
        if s.bot[1] { "bot" } else { "humain" },
        if s.bot[0] { "bot" } else { "humain" },
        if s.bot[1] { "bot" } else { "humain" },
        b2(&s.presents),
        b2(&s.prets),
        co.join(","),
        s.version,
        ctx.nuage,
        nb,
        appris,
        noms.join(",")
    )
}

fn json_vide(ctx: &Contexte) -> String {
    let noms: Vec<String> = NOMS.iter().map(|n| format!("\"{}\"", n)).collect();
    let (nb, appris) = if ctx.nuage { (0, false) } else { (compter_parties(), lire_poids(FICHIER_POIDS).is_some()) };
    format!("{{\"vide\":true,\"noms\":[{}],\"nb_parties\":{},\"poids_appris\":{},\"nuage\":{}}}", noms.join(","), nb, appris, ctx.nuage)
}

fn json_salle(s: &Salle, moi: &[u8], ctx: &Contexte) -> String {
    let mut out = String::from("{\"vide\":false,");
    out.push_str(&json_debut(s, moi, ctx));
    let e = match &s.etat {
        None => {
            // salle d'attente
            let dk: Vec<String> = s
                .decks
                .iter()
                .map(|d| match d {
                    Some(d) => format!("[{}]", d.iter().map(|&i| format!("\"{}\"", NOMS[i as usize])).collect::<Vec<_>>().join(",")),
                    None => "null".to_string(),
                })
                .collect();
            out.push_str(&format!("\"phase\":\"attente\",\"decks_choisis\":[{}],\"taille\":{},\"pf\":{},\"niv0\":[{},{}],\"coul\":[{},{}]}}", dk.join(","), s.taille, s.pf, s.niv[0], s.niv[1], s.coul[0], s.coul[1]));
            return out;
        }
        Some(e) => e,
    };
    let j = &e.jeu;
    out.push_str(&format!("\"phase\":\"jeu\",\"R\":{},\"C\":{},\"abandon\":{},\"pf\":{},\"annulable\":{},", j.rows, j.cols, e.abandon, j.regles.premier_ferme, nb_a_annuler(s, moi).is_some()));
    // points : [case, proprietaire, masque fermes, bouclier]
    let pts: Vec<String> = (0..j.nb_cases())
        .filter(|&c| j.pts[c] != AUCUN)
        .map(|c| format!("[{},{},{},{}]", c, j.pts[c], j.fermes[c], if j.boucliers[c] { 1 } else { 0 }))
        .collect();
    out.push_str(&format!("\"pts\":[{}],", pts.join(",")));
    let resa: Vec<String> = (0..j.nb_cases())
        .filter(|&c| j.resa[c] != 0)
        .map(|c| format!("[{},{},{}]", c, j.resa[c], j.resa_ligne[c]))
        .collect();
    out.push_str(&format!("\"resa\":[{}],", resa.join(",")));
    let creux: Vec<Cell> = (0..j.nb_cases() as Cell).filter(|&c| j.creux[c as usize] > 0).collect();
    out.push_str(&format!("\"creux\":{},", liste_cases(&creux)));
    let absentes: Vec<Cell> = (0..j.nb_cases() as Cell).filter(|&c| !j.existe[c as usize]).collect();
    out.push_str(&format!("\"absentes\":{},", liste_cases(&absentes)));
    let figs: Vec<String> = j
        .figs
        .iter()
        .map(|f| {
            format!(
                "{{\"id\":{},\"j\":{},\"nom\":\"{}\",\"cases\":{},\"ordre\":{},\"poly\":{},\"creux\":{},\"perm\":{},\"pointille\":{},\"retires\":{}}}",
                f.id,
                f.owner,
                NOMS[f.nom as usize],
                liste_cases(&f.cases),
                liste_cases(&ordre_figure(j, f)),
                est_poly(f.nom),
                liste_cases(&f.creux),
                permanente(f.nom),
                f.pointille,
                f.retires
            )
        })
        .collect();
    out.push_str(&format!("\"figs\":[{}],", figs.join(",")));
    let restes: Vec<String> = j.restes.iter().map(|(f, b)| format!("[{},{}]", f, b)).collect();
    let disloc = match j.pile.last() {
        Some(Frame::Disloc { c, .. }) => c.to_string(),
        _ => "null".to_string(),
    };
    out.push_str(&format!("\"restes\":[{}],\"disloc\":{},\"v2\":{},\"niv0\":[{},{}],\"coul\":[{},{}],", restes.join(","), disloc, j.regles.v2, s.niv[0], s.niv[1], s.coul[0], s.coul[1]));
    out.push_str(&format!("\"dec\":[{}],", j.dec.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(",")));
    out.push_str(&format!("\"niveaux\":[{}],", (0..j.n as u8).map(|p| j.niveau(p).to_string()).collect::<Vec<_>>().join(",")));
    out.push_str(&format!("\"ouverts\":[{}],", (0..j.n as u8).map(|p| j.nb_points_ouverts(p).to_string()).collect::<Vec<_>>().join(",")));
    let decks: Vec<String> = e.decks.iter().map(|d| format!("[{}]", d.iter().map(|&i| format!("\"{}\"", NOMS[i as usize])).collect::<Vec<_>>().join(","))).collect();
    out.push_str(&format!("\"decks\":[{}],", decks.join(",")));
    out.push_str(&format!("\"premier\":{},\"joueur\":{},\"tour\":{},\"fini\":{},\"nul\":{},", j.premier, j.joueur, j.tour_n, j.fini(), j.nul));
    match j.gagnant {
        Some(g) => out.push_str(&format!("\"gagnant\":{},", g)),
        None => out.push_str("\"gagnant\":null,"),
    }
    let decideur = j.decideur();
    match decideur {
        Some(d) => out.push_str(&format!("\"decideur\":{},\"titre\":\"{}\",\"kind\":\"{}\",", d, esc(&titre(j)), j.pile.last().map(|f| f.nom()).unwrap_or(""))),
        None => out.push_str("\"decideur\":null,\"titre\":\"\",\"kind\":\"\","),
    }
    // actions : seulement pour le joueur dont c'est le tour
    let a_moi = decideur.map(|d| moi.contains(&d)).unwrap_or(false);
    let mut v: Vec<String> = vec![];
    if a_moi {
        let acts = j.actions_legales();
        for (i, a) in acts.iter().enumerate() {
            v.push(match a {
                Action::Former { nom, cases, cible, creux } => format!(
                    "{{\"i\":{},\"t\":\"former\",\"nom\":\"{}\",\"cases\":{},\"creux\":{},\"cible\":{}}}",
                    i,
                    NOMS[*nom as usize],
                    liste_cases(cases),
                    liste_cases(creux),
                    cible.map(|c| c.to_string()).unwrap_or("null".into())
                ),
                Action::Passer => format!("{{\"i\":{},\"t\":\"passer\"}}", i),
                Action::Stop => format!("{{\"i\":{},\"t\":\"stop\"}}", i),
                Action::Utiliser => format!("{{\"i\":{},\"t\":\"utiliser\"}}", i),
                Action::Garder => format!("{{\"i\":{},\"t\":\"garder\"}}", i),
                Action::Figure(id) => {
                    let cs = j.figs.iter().find(|f| f.id == *id).map(|f| f.cases.clone()).unwrap_or_default();
                    format!("{{\"i\":{},\"t\":\"figure\",\"fig\":{},\"cases\":{}}}", i, id, liste_cases(&cs))
                }
                Action::Ouvrir(c, p) => format!("{{\"i\":{},\"t\":\"ouvrir\",\"cell\":{},\"pour\":{}}}", i, c, p),
                Action::Poser(c) => format!("{{\"i\":{},\"t\":\"poser\",\"cell\":{}}}", i, c),
                Action::Reserver(c) => format!("{{\"i\":{},\"t\":\"reserver\",\"cell\":{}}}", i, c),
                Action::Annuler(c) => format!("{{\"i\":{},\"t\":\"annuler\",\"cell\":{}}}", i, c),
                Action::Cibler(c) => format!("{{\"i\":{},\"t\":\"cibler\",\"cell\":{}}}", i, c),
                Action::Sacrifier(c) => format!("{{\"i\":{},\"t\":\"sacrifier\",\"cell\":{}}}", i, c),
                Action::Bouclier(c) => format!("{{\"i\":{},\"t\":\"bouclier\",\"cell\":{}}}", i, c),
                Action::Debloquer(c) => format!("{{\"i\":{},\"t\":\"debloquer\",\"cell\":{}}}", i, c),
                Action::Disloquer => format!("{{\"i\":{},\"t\":\"disloquer\"}}", i),
                Action::Pointille => format!("{{\"i\":{},\"t\":\"pointille\"}}", i),
            });
        }
    }
    out.push_str(&format!("\"actions\":[{}],", v.join(",")));
    // derniers coups de l'adversaire (du point de vue du spectateur)
    let adverse = if moi.len() == 1 {
        1 - moi[0] as usize
    } else {
        match decideur {
            Some(d) => 1 - d as usize,
            None => 0,
        }
    };
    let derniers: Vec<Cell> = e.derniers[adverse]
        .iter()
        .map(|&(r, k)| (r + j.origine.0, k + j.origine.1))
        .filter(|&(r, k)| j.existe_en(r, k))
        .map(|(r, k)| j.cell(r, k))
        .collect();
    out.push_str(&format!("\"derniers\":{},", liste_cases(&derniers)));
    let jr: Vec<String> = e.journal.iter().rev().take(40).map(|(p, t, l)| format!("[{},{},\"{}\"]", p, t, esc(l))).collect();
    out.push_str(&format!("\"journal\":[{}]}}", jr.join(",")));
    out
}

fn compter_parties() -> usize {
    std::fs::read_dir(DOSSIER)
        .map(|r| r.filter_map(|e| e.ok()).filter(|e| e.path().extension().map(|x| x == "txt").unwrap_or(false)).count())
        .unwrap_or(0)
}

// ------------------------------------------------------------------ parties
fn ajouter(fichier: &str, texte: &str) {
    if fichier.is_empty() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(fichier) {
        let _ = f.write_all(texte.as_bytes());
    }
}

fn enregistrer(e: &mut Etat, p: u8, humain: bool, a: &Action) {
    let t = e.jeu.texte_action(a);
    ajouter(&e.fichier, &format!("C {} {} {}\n", p, if humain { "h" } else { "b" }, t));
}

/// Applique une action à l'état (journal, cases du dernier tour, moteur) sans toucher au fichier.
fn appliquer_etat(e: &mut Etat, a: &Action, p: u8) {
    let tour = e.jeu.tour_n;
    let l = libelle(&e.jeu, a);
    e.journal.push((p, tour, l));
    let pi = p as usize;
    if e.dernier_tour[pi] != tour {
        e.derniers[pi].clear();
        e.dernier_tour[pi] = tour;
    }
    for c in cellules(a) {
        let (r, k) = e.jeu.rc(c);
        let c = (r - e.jeu.origine.0, k - e.jeu.origine.1);
        if !e.derniers[pi].contains(&c) {
            e.derniers[pi].push(c);
        }
    }
    e.jeu.jouer(a);
}

fn appliquer(e: &mut Etat, a: &Action, humain: bool) {
    let p = e.jeu.decideur().unwrap();
    enregistrer(e, p, humain, a);
    e.histo.push((p, a.clone(), humain));
    appliquer_etat(e, a, p);
    if e.jeu.fini() && !e.fin_ecrite {
        e.fin_ecrite = true;
        let f = match e.jeu.gagnant {
            Some(g) => format!("F gagnant:{}\n", g),
            None => "F nulle\n".to_string(),
        };
        ajouter(&e.fichier, &f);
    }
}

/// Combien d'actions faut-il retirer pour annuler le dernier coup de ce joueur ? None = impossible.
/// - contre le bot : on retire aussi les réponses du bot qui ont suivi ;
/// - même écran : une action ;
/// - en ligne : seulement si l'adversaire n'a pas encore joué depuis.
fn nb_a_annuler(s: &Salle, moi: &[u8]) -> Option<usize> {
    let e = s.etat.as_ref()?;
    if e.jeu.fini() || moi.is_empty() {
        return None;
    }
    let n = e.histo.len();
    if s.jetons[0] == s.jetons[1] && !s.bot[0] && !s.bot[1] {
        return if n > 0 { Some(1) } else { None }; // même écran
    }
    let mut k = 0;
    while k < n {
        let (p, _, humain) = &e.histo[n - 1 - k];
        k += 1;
        if moi.contains(p) && *humain {
            return Some(k);
        }
        if !s.bot[*p as usize] {
            return None; // un autre humain a joué entre-temps
        }
    }
    None
}

fn annuler_api(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    let moi = mes_sieges(&s, &jeton);
    let k = nb_a_annuler(&s, &moi).ok_or("rien à annuler pour le moment")?;
    {
        let e = s.etat.as_mut().unwrap();
        let n = e.histo.len() - k;
        e.histo.truncate(n);
        e.jeu = e.initial.clone();
        e.journal.clear();
        e.derniers = [vec![], vec![]];
        e.dernier_tour = [-1, -1];
        let h: Vec<(u8, Action, bool)> = e.histo.clone();
        for (p, a, _) in &h {
            appliquer_etat(e, a, *p);
        }
        for _ in 0..k {
            ajouter(&e.fichier, "U\n");
        }
    }
    s.version += 1;
    s.partie += 1;
    s.activite = Instant::now();
    let rep = json_salle(&s, &moi, ctx);
    drop(s);
    lancer_pilote(&sa);
    Ok(rep)
}

/// Fait jouer le bot dans un fil à part, une action à la fois : la salle n'est verrouillée que le temps
/// d'appliquer l'action, donc les navigateurs voient chaque étape.
fn lancer_pilote(salle: &Arc<Mutex<Salle>>) {
    {
        let mut s = verrou(salle);
        if s.pilote || !au_bot(&s) {
            return;
        }
        s.pilote = true;
    }
    let salle = salle.clone();
    std::thread::spawn(move || {
        let mut prochaine = Instant::now() + PAUSE_BOT;
        loop {
            // copie de la position, puis réflexion sans bloquer la salle
            let (jeu, mut bot, p, partie) = {
                let mut s = verrou(&salle);
                if !au_bot(&s) {
                    s.pilote = false;
                    return;
                }
                let e = s.etat.as_ref().unwrap();
                let p = e.jeu.decideur().unwrap();
                (e.jeu.clone(), e.bots[p as usize].clone(), p, s.partie)
            };
            let a = bot.choisir(&jeu);
            std::thread::sleep(prochaine.saturating_duration_since(Instant::now()));
            let mut s = verrou(&salle);
            if s.partie != partie {
                continue; // coup annulé, abandon… : on repart de la nouvelle position
            }
            if let Some(e) = s.etat.as_mut() {
                e.bots[p as usize] = bot;
                appliquer(e, &a, false);
            }
            s.version += 1;
            s.activite = Instant::now();
            prochaine = Instant::now() + PAUSE_BOT;
        }
    });
}

/// Est-ce au bot de décider ?
fn au_bot(s: &Salle) -> bool {
    s.etat.as_ref().and_then(|e| e.jeu.decideur()).map_or(false, |p| s.bot[p as usize])
}

fn lire_deck(txt: &str) -> Result<Vec<u8>, String> {
    let mut d = vec![];
    for n in txt.split(',') {
        d.push(id_figure(n.trim()).ok_or(format!("figure inconnue : {}", n))?);
    }
    let mut u = d.clone();
    u.sort();
    u.dedup();
    if u.len() != d.len() || d.is_empty() || d.len() > NOMS.len() {
        return Err("un deck contient au moins une figure (toutes différentes), toutes différentes".into());
    }
    Ok(d)
}

/// Démarre (ou redémarre) la partie d'une salle dont les decks sont tous choisis.
fn demarrer(s: &mut Salle) {
    let decks: Vec<Vec<u8>> = s.decks.iter().map(|d| d.clone().unwrap()).collect();
    let premier = match (s.dernier_premier, s.premier) {
        (Some(d), _) => 1 - d, // revanche : on alterne
        (None, Some(p)) => p,
        (None, None) => (alea_u64() % 2) as u8,
    };
    s.nb_manches += 1;
    s.dernier_premier = Some(premier);
    let mut regles = Regles::default();
    regles.premier_ferme = s.pf;
    regles.auto_passer = true;
    let mut jeu = nouveau_jeu(s.taille, s.taille, premier, &decks, regles);
    jeu.definir_niveaux(s.niv.to_vec());
    let initial = jeu.clone();
    let w = if s.appris { lire_poids(FICHIER_POIDS).unwrap_or_else(poids_defaut) } else { poids_defaut() };
    let budget = match s.prof {
        1 => None,
        2 => Some(4.0),
        _ => Some(15.0),
    };
    let bots = vec![Bot::new(w.clone(), s.prof, alea_u64()).avec_budget(budget), Bot::new(w, s.prof, alea_u64()).avec_budget(budget)];
    let _ = std::fs::create_dir_all(DOSSIER);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let fichier = format!("{}/partie-{}-{}-{}.txt", DOSSIER, stamp, s.code, s.nb_manches);
    let mode_txt = |b: bool| if b { "bot" } else { "humain" };
    ajouter(&fichier, &entete(s.taille, s.taille, premier, &decks, &[mode_txt(s.bot[0]), mode_txt(s.bot[1])], s.pf, true, 3, &s.niv));
    ajouter(&fichier, &format!("N {}\t{}\n", s.pseudos[0].replace('\t', " "), s.pseudos[1].replace('\t', " ")));
    s.etat = Some(Etat {
        jeu,
        bots,
        journal: vec![],
        derniers: [vec![], vec![]],
        dernier_tour: [-1, -1],
        fichier,
        fin_ecrite: false,
        decks,
        abandon: false,
        initial,
        histo: vec![],
    });
    s.partie += 1;
    s.version += 1;
}

// ------------------------------------------------------------------ actions de l'API
fn mes_sieges(s: &Salle, jeton: &str) -> Vec<u8> {
    if jeton.is_empty() {
        return vec![];
    }
    (0..2u8).filter(|&i| s.jetons[i as usize] == jeton).collect()
}

fn trouver_salle(ctx: &Contexte, code: &str) -> Result<Arc<Mutex<Salle>>, String> {
    let code = code.trim().to_uppercase();
    verrou(&ctx.salles).get(&code).cloned().ok_or_else(|| "Cette salle n'existe pas (ou elle a expiré).".to_string())
}

fn creer(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let get = |k: &str, d: &str| f.get(k).cloned().unwrap_or(d.to_string());
    let adversaire = get("adversaire", "bot");
    let nom = pseudo_propre(&get("nom", ""), "Joueur");
    let siege: usize = match get("siege", "0").as_str() {
        "1" => 1,
        "alea" => (alea_u64() % 2) as usize,
        _ => 0,
    };
    let premier = match get("premier", "alea").as_str() {
        "0" => Some(0),
        "1" => Some(1),
        _ => None,
    };
    let taille: i32 = get("taille", "12").parse().map_err(|_| "taille invalide")?;
    if !(8..=20).contains(&taille) {
        return Err("la taille doit être entre 8 et 20".into());
    }
    let prof: u32 = get("prof", "1").parse().unwrap_or(1).clamp(1, ctx.prof_max);
    let appris = get("style", "base") == "appris" && !ctx.nuage;
    let jeton = jeton_neuf();
    let mut s = Salle {
        code: String::new(),
        jetons: [String::new(), String::new()],
        pseudos: [String::new(), String::new()],
        bot: [false, false],
        presents: [false, false],
        prets: [false, false],
        decks: [None, None],
        taille,
        premier,
        prof,
        appris,
        version: 1,
        etat: None,
        activite: Instant::now(),
        vu: [None, None],
        dernier_premier: None,
        pf: get("pf", "1") != "0",
        nb_manches: 0,
        niv: [get("niv0", "0").parse().unwrap_or(0i32).clamp(0, 10), get("niv1", "0").parse().unwrap_or(0i32).clamp(0, 10)],
        pilote: false,
        partie: 0,
        coul: [0, 1],
    };
    {
        let c0: u8 = get("coul0", "0").parse().unwrap_or(0) % NB_COULEURS;
        let mut c1: u8 = get("coul1", "1").parse().unwrap_or(1) % NB_COULEURS;
        if c1 == c0 {
            c1 = (c0 + 1) % NB_COULEURS;
        }
        s.coul = [c0, c1];
    }
    s.code = {
        let mut salles = verrou(&ctx.salles);
        // ménage AVANT de compter : sinon un serveur plein de salles abandonnées le resterait
        salles.retain(|_, v| v.try_lock().map(|g| g.activite.elapsed() <= Duration::from_secs(12 * 3600)).unwrap_or(true));
        if salles.len() >= MAX_SALLES {
            return Err("Le serveur est plein pour l'instant, réessayez plus tard.".into());
        }
        code_neuf(&salles)
    };
    match adversaire.as_str() {
        "ami" => {
            let d = lire_deck(&get(&format!("deck{}", siege), ""))?;
            s.jetons[siege] = jeton.clone();
            s.pseudos[siege] = nom;
            s.pseudos[1 - siege] = "(en attente)".into();
            s.presents[siege] = true;
            s.prets[siege] = true;
            s.decks[siege] = Some(d);
        }
        "bot" | "ecran" => {
            let d0 = lire_deck(&get("deck0", ""))?;
            let d1 = lire_deck(&get("deck1", ""))?;
            s.decks = [Some(d0), Some(d1)];
            s.presents = [true, true];
            s.prets = [true, true];
            if adversaire == "bot" {
                s.bot[1 - siege] = true;
                s.jetons[siege] = jeton.clone();
                s.pseudos[siege] = nom;
                s.pseudos[1 - siege] = "Bot".into();
            } else {
                s.jetons = [jeton.clone(), jeton.clone()];
                s.pseudos = [format!("{} (J1)", nom), format!("{} (J2)", nom)];
                if nom == "Joueur" {
                    s.pseudos = ["Joueur 1".into(), "Joueur 2".into()];
                }
            }
            demarrer(&mut s);
        }
        _ => return Err("adversaire inconnu".into()),
    }
    let moi = mes_sieges(&s, &jeton);
    let mut rep = json_salle(&s, &moi, ctx);
    rep.pop(); // enlève '}' final
    rep.push_str(&format!(",\"jeton\":\"{}\"}}", jeton));
    let mut salles = verrou(&ctx.salles);
    if salles.contains_key(&s.code) {
        return Err("Conflit de code de salle, réessayez.".into());
    }
    let code = s.code.clone();
    let sa = Arc::new(Mutex::new(s));
    salles.insert(code, sa.clone());
    drop(salles);
    lancer_pilote(&sa);
    Ok(rep)
}

fn rejoindre(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let nom = pseudo_propre(f.get("nom").map(|x| x.as_str()).unwrap_or(""), "Invité");
    let i = (0..2).find(|&i| !s.bot[i] && !s.presents[i] && s.jetons[i].is_empty()).ok_or("Cette salle est déjà complète.")?;
    let jeton = jeton_neuf();
    s.jetons[i] = jeton.clone();
    s.pseudos[i] = nom;
    s.presents[i] = true;
    s.version += 1;
    s.activite = Instant::now();
    let moi = vec![i as u8];
    let mut rep = json_salle(&s, &moi, ctx);
    rep.pop();
    rep.push_str(&format!(",\"jeton\":\"{}\"}}", jeton));
    Ok(rep)
}

fn pret(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    let moi = mes_sieges(&s, &jeton);
    if moi.len() != 1 || s.etat.is_some() {
        return Err("action impossible".into());
    }
    let i = moi[0] as usize;
    s.decks[i] = Some(lire_deck(f.get("deck").map(|x| x.as_str()).unwrap_or(""))?);
    if let Some(c) = f.get("coul").and_then(|x| x.parse::<u8>().ok()) {
        let c = c % NB_COULEURS;
        if c != s.coul[1 - i] {
            s.coul[i] = c;
        }
    }
    s.prets[i] = true;
    s.version += 1;
    s.activite = Instant::now();
    if (0..2).all(|k| s.prets[k]) {
        demarrer(&mut s);
    }
    Ok(json_salle(&s, &moi, ctx))
}

fn revanche(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    let moi = mes_sieges(&s, &jeton);
    if moi.is_empty() {
        return Err("action impossible".into());
    }
    let fini = s.etat.as_ref().map(|e| e.jeu.fini()).unwrap_or(false);
    if !fini {
        return Err("la partie n'est pas terminée".into());
    }
    if s.jetons[0] == s.jetons[1] || s.bot[0] || s.bot[1] {
        return Err("la revanche n'existe qu'entre deux joueurs en ligne".into());
    }
    // retour à la salle d'attente (chacun peut changer de deck)
    s.etat = None;
    s.prets = [s.bot[0], s.bot[1]];
    s.version += 1;
    s.activite = Instant::now();
    Ok(json_salle(&s, &moi, ctx))
}

fn jouer_api(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    let moi = mes_sieges(&s, &jeton);
    let v: u64 = f.get("version").and_then(|x| x.parse().ok()).unwrap_or(0);
    let i: usize = f.get("i").and_then(|x| x.parse().ok()).ok_or("action manquante")?;
    if v != s.version {
        return Err("action périmée".into());
    }
    {
        let e = s.etat.as_mut().ok_or("la partie n'a pas commencé")?;
        if e.jeu.fini() {
            return Err("la partie est terminée".into());
        }
        let d = e.jeu.decideur().ok_or("aucune décision")?;
        if !moi.contains(&d) {
            return Err("ce n'est pas votre tour".into());
        }
        let acts = e.jeu.actions_legales();
        let a = acts.get(i).ok_or("action invalide")?.clone();
        appliquer(e, &a, true);
    }
    s.version += 1;
    s.activite = Instant::now();
    let rep = json_salle(&s, &moi, ctx);
    drop(s);
    lancer_pilote(&sa);
    Ok(rep)
}

fn abandonner(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    let moi = mes_sieges(&s, &jeton);
    if moi.len() != 1 {
        return Err("action impossible".into());
    }
    let me = moi[0];
    if let Some(e) = s.etat.as_mut() {
        if !e.jeu.fini() {
            e.jeu.gagnant = Some(1 - me);
            e.abandon = true; // (le pilote du bot s'arrête de lui-même : la partie est finie)
            e.fin_ecrite = true;
            ajouter(&e.fichier, &format!("F abandon:{}\n", me));
        }
    }
    s.version += 1;
    Ok(json_salle(&s, &moi, ctx))
}

fn etat_api(ctx: &Contexte, q: &HashMap<String, String>) -> Result<String, String> {
    let code = q.get("salle").map(|x| x.as_str()).unwrap_or("");
    if code.is_empty() {
        return Ok(json_vide(ctx));
    }
    let sa = trouver_salle(ctx, code)?;
    let mut s = verrou(&sa);
    let jeton = q.get("jeton").cloned().unwrap_or_default();
    let moi = mes_sieges(&s, &jeton);
    for &m in &moi {
        s.vu[m as usize] = Some(Instant::now());
    }
    let v: u64 = q.get("v").and_then(|x| x.parse().ok()).unwrap_or(0);
    let co: Vec<String> = (0..2).map(|i| (s.vu[i].map(|t| t.elapsed().as_secs() < 8).unwrap_or(false) || s.bot[i]).to_string()).collect();
    if v == s.version && q.get("v").is_some() {
        return Ok(format!("{{\"inchange\":true,\"co\":[{}]}}", co.join(",")));
    }
    Ok(json_salle(&s, &moi, ctx))
}

fn texte_partie(ctx: &Contexte, q: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, q.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let s = verrou(&sa);
    let moi = mes_sieges(&s, q.get("jeton").map(|x| x.as_str()).unwrap_or(""));
    if moi.is_empty() {
        return Err("accès refusé".into());
    }
    let e = s.etat.as_ref().ok_or("pas de partie")?;
    std::fs::read_to_string(&e.fichier).map_err(|_| "fichier de partie introuvable".to_string())
}

fn exporter_tout(ctx: &Contexte, q: &HashMap<String, String>) -> Result<String, String> {
    match (&ctx.cle_admin, q.get("cle")) {
        (Some(a), Some(c)) if a == c && !a.is_empty() => {}
        (None, _) if !ctx.nuage => {}
        _ => return Err("accès refusé".into()),
    }
    let mut noms: Vec<_> = std::fs::read_dir(DOSSIER)
        .map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|x| x == "txt").unwrap_or(false)).collect())
        .unwrap_or_default();
    noms.sort();
    let mut out = String::new();
    for p in noms {
        if let (Some(n), Ok(t)) = (p.file_name().and_then(|n| n.to_str()), std::fs::read_to_string(&p)) {
            out.push_str(&format!("### {}\n{}", n, t));
            if !t.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    Ok(out)
}

/// perm importer fichier [dossier] : redécoupe un export en fichiers de parties.
pub fn importer(fichier: &str, dossier: &str) {
    let t = match std::fs::read_to_string(fichier) {
        Ok(t) => t,
        Err(e) => {
            println!("Lecture impossible : {}", e);
            return;
        }
    };
    let _ = std::fs::create_dir_all(dossier);
    let (mut n, mut cur, mut buf) = (0, String::new(), String::new());
    let ecrire = |cur: &str, buf: &str, n: &mut i32| {
        if cur.is_empty() || buf.is_empty() {
            return;
        }
        let nom: String = cur.chars().filter(|c| c.is_alphanumeric() || "-_.".contains(*c)).collect();
        if std::fs::write(format!("{}/{}", dossier, nom), buf).is_ok() {
            *n += 1;
        }
    };
    for l in t.lines() {
        if let Some(nom) = l.strip_prefix("### ") {
            ecrire(&cur, &buf, &mut n);
            cur = nom.trim().to_string();
            buf.clear();
        } else {
            buf.push_str(l);
            buf.push('\n');
        }
    }
    ecrire(&cur, &buf, &mut n);
    println!("{} partie(s) écrite(s) dans le dossier « {} ».", n, dossier);
}

// ------------------------------------------------------------------ HTTP
fn repondre_plus(flux: &mut TcpStream, code: &str, type_: &str, corps: &[u8], extra: &str, tete_seule: bool) {
    let en_tete = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n{}\r\n",
        code,
        type_,
        corps.len(),
        extra
    );
    let _ = flux.write_all(en_tete.as_bytes());
    if !tete_seule {
        let _ = flux.write_all(corps);
    }
}

fn repondre(flux: &mut TcpStream, code: &str, type_: &str, corps: &[u8]) {
    repondre_plus(flux, code, type_, corps, "", false);
}

fn json_ou_erreur(flux: &mut TcpStream, r: Result<String, String>) {
    match r {
        Ok(s) => repondre(flux, "200 OK", "application/json", s.as_bytes()),
        Err(m) => repondre(flux, "400 Bad Request", "application/json", format!("{{\"erreur\":\"{}\"}}", esc(&m)).as_bytes()),
    }
}

fn traiter(mut flux: TcpStream, ctx: Arc<Contexte>) {
    let _ = flux.set_read_timeout(Some(Duration::from_secs(15)));
    let mut tampon: Vec<u8> = vec![];
    let mut bloc = [0u8; 4096];
    let fin_entete;
    loop {
        match flux.read(&mut bloc) {
            Ok(0) | Err(_) => return,
            Ok(n) => tampon.extend_from_slice(&bloc[..n]),
        }
        if let Some(p) = tampon.windows(4).position(|w| w == b"\r\n\r\n") {
            fin_entete = p + 4;
            break;
        }
        if tampon.len() > 65536 {
            return;
        }
    }
    let entete = String::from_utf8_lossy(&tampon[..fin_entete]).to_string();
    let mut lignes = entete.lines();
    let premiere = lignes.next().unwrap_or("");
    let mut it = premiere.split(' ');
    let methode = it.next().unwrap_or("").to_string();
    let cible = it.next().unwrap_or("/").to_string();
    let (chemin, requete) = match cible.split_once('?') {
        Some((c, q)) => (c.to_string(), q.to_string()),
        None => (cible.clone(), String::new()),
    };
    if chemin.starts_with("/api/") && chemin != "/api/etat" {
        println!("requête : {} {}", methode, chemin);
    }
    let longueur: usize = entete
        .lines()
        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
        .unwrap_or(0);
    if longueur > 200_000 {
        return;
    }
    while tampon.len() < fin_entete + longueur {
        match flux.read(&mut bloc) {
            Ok(0) | Err(_) => break,
            Ok(n) => tampon.extend_from_slice(&bloc[..n]),
        }
    }
    let corps = String::from_utf8_lossy(&tampon[fin_entete..]).to_string();
    let f = formulaire(&corps);
    let q = formulaire(&requete);
    let tete = methode == "HEAD";
    let methode = if tete { "GET".to_string() } else { methode };
    match (methode.as_str(), chemin.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => repondre_plus(&mut flux, "200 OK", "text/html", INDEX.as_bytes(), "", tete),
        ("GET", "/api/etat") => {
            let r = etat_api(&ctx, &q);
            json_ou_erreur(&mut flux, r)
        }
        ("GET", "/api/figures") => repondre(&mut flux, "200 OK", "application/json", json_figures().as_bytes()),
        ("POST", "/api/creer") => {
            let r = creer(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("POST", "/api/rejoindre") => {
            let r = rejoindre(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("POST", "/api/pret") => {
            let r = pret(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("POST", "/api/revanche") => {
            let r = revanche(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("POST", "/api/annuler") => {
            let r = annuler_api(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("POST", "/api/abandon") => {
            let r = abandonner(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("POST", "/api/jouer") => {
            let r = jouer_api(&ctx, &f);
            json_ou_erreur(&mut flux, r)
        }
        ("GET", "/api/partie") => match texte_partie(&ctx, &q) {
            Ok(t) => {
                let nom = q.get("salle").map(|s| s.to_uppercase()).unwrap_or_default();
                let nom: String = nom.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                repondre_plus(&mut flux, "200 OK", "text/plain", t.as_bytes(), &format!("Content-Disposition: attachment; filename=\"partie-{}.txt\"\r\n", nom), false)
            }
            Err(m) => repondre(&mut flux, "403 Forbidden", "text/plain", m.as_bytes()),
        },
        ("GET", "/api/export") => match exporter_tout(&ctx, &q) {
            Ok(t) => repondre_plus(&mut flux, "200 OK", "text/plain", t.as_bytes(), "Content-Disposition: attachment; filename=\"toutes-les-parties.txt\"\r\n", false),
            Err(m) => repondre(&mut flux, "403 Forbidden", "text/plain", m.as_bytes()),
        },
        ("POST", "/api/apprendre") => {
            if ctx.nuage {
                repondre(&mut flux, "403 Forbidden", "application/json", b"{\"erreur\":\"indisponible en ligne\"}");
            } else {
                let rapport = apprendre::apprendre(DOSSIER, None, FICHIER_POIDS, 300);
                let s = format!("{{\"rapport\":\"{}\"}}", esc(&rapport));
                repondre(&mut flux, "200 OK", "application/json", s.as_bytes());
            }
        }
        _ => repondre(&mut flux, "404 Not Found", "text/plain", b"introuvable"),
    }
}

fn adresse_reseau() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// `reseau` : écouter aussi les autres appareils du réseau local (téléphone sur le même Wi-Fi).
pub fn lancer(port_depart: u16, reseau: bool) {
    let port_nuage: Option<u16> = std::env::var("PORT").ok().and_then(|p| p.parse().ok());
    let nuage = port_nuage.is_some();
    let ctx = Arc::new(Contexte {
        salles: Mutex::new(HashMap::new()),
        nuage,
        cle_admin: std::env::var("PERM_CLE").ok().filter(|c| !c.is_empty()),
        prof_max: std::env::var("PERM_PROF_MAX").ok().and_then(|p| p.parse().ok()).unwrap_or(if nuage { 2 } else { 3 }),
    });
    let mut ecoute = None;
    let mut port = port_depart;
    if let Some(p) = port_nuage {
        match TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => {
                ecoute = Some(l);
                port = p;
            }
            Err(e) => {
                println!("Impossible d'écouter le port {} : {}", p, e);
                return;
            }
        }
    } else {
        let hote = if reseau { "0.0.0.0" } else { "127.0.0.1" };
        for p in port_depart..port_depart + 20 {
            if let Ok(l) = TcpListener::bind((hote, p)) {
                ecoute = Some(l);
                port = p;
                break;
            }
        }
    }
    let ecoute = match ecoute {
        Some(l) => l,
        None => {
            println!("Impossible d'ouvrir un port local (de {} à {}). Un autre programme ou un pare-feu bloque peut-être.", port_depart, port_depart + 19);
            attendre_entree();
            return;
        }
    };
    if nuage {
        println!("Le Jeu de la Perm écoute sur le port {} (mode en ligne).", port);
    } else {
        let url = format!("http://localhost:{}", port);
        println!("Le Jeu de la Perm est prêt : {}", url);
        println!();
        println!("  1. Laissez CETTE fenêtre ouverte pendant que vous jouez (elle est le serveur).");
        println!("  2. Ouvrez votre navigateur (Chrome, Edge...) et tapez {} dans sa barre d'adresse.", url);
        println!("     (ne tapez pas l'adresse ici, dans PowerShell).");
        println!("  3. Pour arrêter : Ctrl+C dans cette fenêtre, ou fermez-la.");
        if reseau {
            match adresse_reseau() {
                Some(ip) => println!("  Sur un téléphone connecté au même Wi-Fi : http://{}:{}", ip, port),
                None => println!("  Sur un téléphone du même Wi-Fi : http://<adresse IP de cet ordinateur>:{}", port),
            }
            println!("  (Si Windows demande d'autoriser le réseau, acceptez pour les réseaux privés.)");
        }
        // « localhost » peut désigner ::1 (IPv6) sur certains ordinateurs : on écoute aussi là-dessus
        if let Ok(l6) = TcpListener::bind(("::1", port)) {
            let c6 = ctx.clone();
            std::thread::spawn(move || boucle(l6, c6));
        }
        println!("En attente de connexions... (chaque requête s'affichera ci-dessous)");
    }
    boucle(ecoute, ctx);
    println!("Le serveur s'est arrêté de façon inattendue.");
    attendre_entree();
}

pub fn attendre_entree() {
    println!("Appuyez sur Entrée pour fermer cette fenêtre.");
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
}

fn boucle(ecoute: TcpListener, ctx: Arc<Contexte>) {
    for flux in ecoute.incoming() {
        if let Ok(f) = flux {
            let c = ctx.clone();
            std::thread::spawn(move || traiter(f, c));
        }
    }
}
