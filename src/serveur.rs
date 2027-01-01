//! Serveur : sert l'interface (index.html) et une petite API JSON. Aucune dépendance externe.
//!
//! Chaque partie vit dans une « salle » (code de 5 lettres). Une salle a deux sièges ; chaque siège est
//! tenu par un humain (qui prouve son identité avec un jeton secret) ou par le bot. Trois façons de jouer :
//!   - contre le bot ;
//!   - à deux sur le même écran (un seul jeton pour les deux sièges) ;
//!   - contre un ami en ligne : l'ami rejoint avec le code, chacun choisit son deck, puis la partie démarre.
//! Les navigateurs interrogent régulièrement /api/etat (qui répond « inchangé » s'il n'y a rien de neuf).

use crate::bot::*;
use crate::gabarits::{gab, NOMS};
use crate::jeu::*;
use crate::partie::*;
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use crate::casse;
use crate::decks;
use crate::temps::{epoque_ms, Instant};
use std::collections::VecDeque;
use std::time::Duration;

pub const DOSSIER: &str = "parties";
pub const FICHIER_POIDS: &str = "poids.txt";
const MAX_SALLES: usize = 300;
const NB_COULEURS: u8 = 10;
/// Temps laissé entre deux actions du bot, pour qu'on puisse suivre ce qu'il fait.
const PAUSE_BOT: Duration = Duration::from_millis(500);
/// Plus lent pour montrer la solution d'un casse-tête.
const PAUSE_DEMO: Duration = Duration::from_millis(1100);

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
    textes: Vec<String>,                // le texte de chacune de ces actions (pour la sauvegarde)
}

/// Méga tirage : toutes les figures sont sur la table, chacun choisit à son tour.
struct Tirage {
    n: usize,                    // figures par deck
    cartes: Vec<u8>,
    pris: Vec<Option<u8>>,       // siège qui a pris chaque carte
    ordre: Vec<u8>,              // siège qui choisit à chaque étape
    k: usize,
    premier: u8,                 // qui commencera la partie (l'autre choisit en premier)
}

impl Tirage {
    fn deck(&self, siege: u8) -> Vec<u8> {
        (0..self.cartes.len()).filter(|&i| self.pris[i] == Some(siege)).map(|i| self.cartes[i]).collect()
    }
    fn a_qui(&self) -> u8 {
        self.ordre[self.k.min(self.ordre.len() - 1)]
    }
    fn permis(&self, siege: u8, i: usize) -> bool {
        self.k < self.ordre.len() && self.a_qui() == siege && i < self.cartes.len() && self.pris[i].is_none() && !self.deck(siege).contains(&self.cartes[i])
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Statut {
    EnCours,
    Riposte, // l'adversaire montre comment il gagne
    Reussi,
    Rate,
    Demo, // la solution se joue toute seule
    DemoFinie,
}

struct EtatEnigme {
    e: casse::Enigme,
    statut: Statut,
    solution: VecDeque<String>,
}

pub(crate) struct Salle {
    code: String,
    inst: u64, // change si la salle est recréée (serveur redémarré) : les navigateurs savent alors qu'ils peuvent la remettre à jour
    jetons: [String; 2], // empreinte du jeton de chaque siège ; vide = siège pas encore pris ; les deux égaux = même écran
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
    prochaine: Instant, // pas d'action automatique avant
    tirage_n: Option<usize>, // mode méga tirage
    tirage: Option<Tirage>,
    enigme: Option<EtatEnigme>,
    coul: [u8; 2],  // couleur choisie (indice de palette) de chaque siège
}

pub struct Contexte {
    pub(crate) salles: Mutex<HashMap<String, Arc<Mutex<Salle>>>>,
    pub(crate) nuage: bool,
    pub(crate) cle_admin: Option<String>,
    pub(crate) prof_max: u32,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------ utilitaires
static COMPTEUR: AtomicU64 = AtomicU64::new(1);

fn alea_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(epoque_ms().to_bits());
    h.write_u64(COMPTEUR.fetch_add(1, Ordering::Relaxed));
    h.finish()
}

fn jeton_neuf() -> String {
    format!("{:016x}{:016x}", alea_u64(), alea_u64())
}

/// On ne garde que l'empreinte des jetons : elle peut figurer dans une partie sauvegardée sans livrer le jeton.
fn empreinte(jeton: &str) -> String {
    use std::hash::Hasher;
    let h = |graine: u64| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        h.write_u64(graine);
        h.write(jeton.as_bytes());
        h.finish()
    };
    format!("{:016x}{:016x}", h(0x7065726d), h(0x32303237))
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

pub fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push(' '),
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

pub fn formulaire(corps: &str) -> HashMap<String, String> {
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
        Some(Frame::Debloquer { n, .. }) => format!("Débloquez {} case(s) grisée(s) : elles vous seront réservées pour toujours", n),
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
                let g = gab(i, VERSION).iter().find(|g| g.n == 6).or(gab(i, VERSION).first());
                match g {
                    Some(g) => (g.pts.to_vec(), g.creux.to_vec(), g.cible, true),
                    None => (vec![(0, 0)], vec![], None, true),
                }
            }
            _ => match gab(i, VERSION).first() {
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
        "\"salle\":\"{}\",\"moi\":{},\"pseudos\":[\"{}\",\"{}\"],\"sieges\":[\"{}\",\"{}\"],\"modes\":[\"{}\",\"{}\"],\"presents\":{},\"prets\":{},\"co\":[{}],\"version\":{},\"nuage\":{},\"nb_parties\":{},\"poids_appris\":{},\"noms\":[{}],\"inst\":\"{:x}\",",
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
        noms.join(","),
        s.inst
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
    if let Some(t) = &s.tirage {
        let cartes: Vec<String> = t.cartes.iter().map(|&c| format!("\"{}\"", NOMS[c as usize])).collect();
        let pris: Vec<String> = t.pris.iter().map(|p| p.map(|x| x.to_string()).unwrap_or("null".into())).collect();
        let ordre: Vec<String> = t.ordre.iter().map(|x| x.to_string()).collect();
        out.push_str(&format!(
            "\"phase\":\"tirage\",\"n\":{},\"cartes\":[{}],\"pris\":[{}],\"ordre\":[{}],\"k\":{},\"a_qui\":{},\"premier\":{},\"coul\":[{},{}]}}",
            t.n, cartes.join(","), pris.join(","), ordre.join(","), t.k, t.a_qui(), t.premier, s.coul[0], s.coul[1]
        ));
        return out;
    }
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
            out.push_str(&format!("\"phase\":\"attente\",\"tirage_n\":{},\"decks_choisis\":[{}],\"taille\":{},\"pf\":{},\"niv0\":[{},{}],\"coul\":[{},{}]}}", s.tirage_n.map(|n| n.to_string()).unwrap_or("null".into()), dk.join(","), s.taille, s.pf, s.niv[0], s.niv[1], s.coul[0], s.coul[1]));
            return out;
        }
        Some(e) => e,
    };
    let j = &e.jeu;
    out.push_str(&format!("\"phase\":\"jeu\",\"R\":{},\"C\":{},\"abandon\":{},\"pf\":{},\"annulable\":{},", j.rows, j.cols, e.abandon, j.regles.premier_ferme, nb_a_annuler(s, moi).is_some()));
    if let Some(x) = &s.enigme {
        let statut = match x.statut {
            Statut::EnCours => "encours",
            Statut::Riposte => "riposte",
            Statut::Reussi => "reussi",
            Statut::Rate => "rate",
            Statut::Demo => "demo",
            Statut::DemoFinie => "demofinie",
        };
        let mut figs: Vec<&str> = x.e.solutions[0].iter().filter_map(|c| c.strip_prefix("former ")).filter_map(|c| c.split(' ').next()).collect();
        figs.dedup();
        out.push_str(&format!(
            "\"enigme\":{{\"id\":{},\"titre\":\"{}\",\"but\":\"{}\",\"niveau\":{},\"statut\":\"{}\",\"solutions\":{},\"indice\":[{}]}},",
            x.e.id,
            esc(&x.e.titre),
            if x.e.but == casse::But::Gagner { "gagner" } else { "survivre" },
            x.e.niveau,
            statut,
            x.e.solutions.len(),
            figs.iter().map(|f| format!("\"{}\"", f)).collect::<Vec<_>>().join(",")
        ));
    } else if !moi.is_empty() {
        out.push_str(&format!("\"sauve\":\"{}\",", esc(&sauvegarde(s, moi))));
    }
    out.push_str(&format!("\"coups\":{},", e.histo.len()));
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
    let a_moi = decideur.map(|d| moi.contains(&d)).unwrap_or(false) && s.enigme.as_ref().map_or(true, |x| x.statut == Statut::EnCours);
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
    e.textes.push(e.jeu.texte_action(a).trim_end().to_string());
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
    if e.jeu.fini() && s.enigme.is_none() || moi.is_empty() {
        return None;
    }
    let n = e.histo.len();
    if let Some(x) = &s.enigme {
        // casse-tête : on revient sur son propre dernier coup, même après avoir échoué
        if !matches!(x.statut, Statut::EnCours | Statut::Rate) {
            return None;
        }
        return e.histo.iter().rposition(|h| h.2).map(|i| n - i);
    }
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
        e.textes.truncate(n);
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
    if let Some(x) = s.enigme.as_mut() {
        x.statut = Statut::EnCours;
    }
    s.version += 1;
    s.partie += 1;
    s.activite = Instant::now();
    let rep = json_salle(&s, &moi, ctx);
    drop(s);
    lancer_pilote(&sa);
    Ok(rep)
}

/// Ce qui doit se jouer tout seul : le bot, son choix au méga tirage, ou un casse-tête.
enum Travail {
    Bot { jeu: Jeu, bot: Bot, p: u8 },
    Immediat, // se décide en un instant, la salle verrouillée
}

fn travail(s: &Salle) -> Option<Travail> {
    if let Some(x) = &s.enigme {
        return if matches!(x.statut, Statut::Riposte | Statut::Demo) { Some(Travail::Immediat) } else { None };
    }
    if let Some(t) = &s.tirage {
        return if s.bot[t.a_qui() as usize] { Some(Travail::Immediat) } else { None };
    }
    let e = s.etat.as_ref()?;
    let p = e.jeu.decideur()?;
    if s.bot[p as usize] {
        Some(Travail::Bot { jeu: e.jeu.clone(), bot: e.bots[p as usize].clone(), p })
    } else {
        None
    }
}

fn appliquer_bot(s: &mut Salle, bot: Bot, p: u8, a: &Action) {
    if let Some(e) = s.etat.as_mut() {
        e.bots[p as usize] = bot;
        appliquer(e, a, false);
    }
    s.version += 1;
    s.activite = Instant::now();
    s.prochaine = Instant::now() + PAUSE_BOT;
}

fn appliquer_immediat(s: &mut Salle) {
    if s.enigme.is_some() {
        pas_enigme(s);
        s.prochaine = Instant::now() + PAUSE_DEMO;
    } else if let Some(t) = &s.tirage {
        // le bot prend ce qui l'aide le plus, en tenant compte de ce qu'il enlève à l'adversaire
        let (moi, lui) = (t.a_qui(), 1 - t.a_qui());
        let (dm, dl) = (t.deck(moi), t.deck(lui));
        let valeur = |i: usize| {
            let c = t.cartes[i];
            decks::apport(&dm, c) + if dl.contains(&c) { 0.0 } else { 0.5 * decks::apport(&dl, c) }
        };
        let i = (0..t.cartes.len()).filter(|&i| t.permis(moi, i)).max_by(|&a, &b| valeur(a).partial_cmp(&valeur(b)).unwrap());
        if let Some(i) = i {
            tirer_carte(s, i);
        }
        s.prochaine = Instant::now() + PAUSE_DEMO;
    }
    s.version += 1;
    s.activite = Instant::now();
}

/// Fait jouer le bot dans un fil à part, une action à la fois : la salle n'est verrouillée que le temps
/// d'appliquer l'action, donc les navigateurs voient chaque étape.
#[cfg(not(target_arch = "wasm32"))]
fn lancer_pilote(salle: &Arc<Mutex<Salle>>) {
    {
        let mut s = verrou(salle);
        if s.pilote || travail(&s).is_none() {
            return;
        }
        s.pilote = true;
        s.prochaine = Instant::now() + PAUSE_BOT;
    }
    let salle = salle.clone();
    std::thread::spawn(move || loop {
        // copie de la position, puis réflexion sans bloquer la salle
        let (t, partie, prochaine) = {
            let mut s = verrou(&salle);
            match travail(&s) {
                Some(t) => (t, s.partie, s.prochaine),
                None => {
                    s.pilote = false;
                    return;
                }
            }
        };
        let choix = match t {
            Travail::Bot { jeu, mut bot, p } => {
                let a = bot.choisir(&jeu);
                Some((bot, p, a))
            }
            Travail::Immediat => None,
        };
        std::thread::sleep(prochaine.saturating_duration_since(Instant::now()));
        let mut s = verrou(&salle);
        if s.partie != partie {
            continue; // coup annulé, abandon… : on repart de la nouvelle position
        }
        match choix {
            Some((bot, p, a)) => appliquer_bot(&mut s, bot, p, &a),
            None => appliquer_immediat(&mut s),
        }
    });
}

/// Dans le navigateur (jeu hors connexion) il n'y a pas de fil : chaque demande d'état fait avancer d'un pas.
#[cfg(target_arch = "wasm32")]
fn lancer_pilote(salle: &Arc<Mutex<Salle>>) {
    verrou(salle).prochaine = Instant::now() + PAUSE_BOT;
}
#[cfg(target_arch = "wasm32")]
fn avancer_local(s: &mut Salle) {
    if Instant::now() < s.prochaine {
        return;
    }
    match travail(s) {
        Some(Travail::Bot { jeu, mut bot, p }) => {
            let a = bot.choisir(&jeu);
            appliquer_bot(s, bot, p, &a);
        }
        Some(Travail::Immediat) => appliquer_immediat(s),
        None => {}
    }
}

// ------------------------------------------------------------------ méga tirage
fn commencer_tirage(s: &mut Salle, n: usize) {
    let premier = match (s.dernier_premier, s.premier) {
        (Some(d), _) => 1 - d,
        (None, Some(p)) => p,
        (None, None) => (alea_u64() % 2) as u8,
    };
    let mut cartes: Vec<u8> = (0..NOMS.len() as u8).collect();
    cartes.insert(1, ANGLE); // deux angles : personne n'en est privé
    // ordre 1-2-2-…-2-1 ; celui qui jouera en second choisit en premier
    let ordre = (0..2 * n).map(|k| if k == 0 || ((k - 1) / 2) % 2 == 1 { 1 - premier } else { premier }).collect();
    s.etat = None;
    s.tirage = Some(Tirage { n, pris: vec![None; cartes.len()], cartes, ordre, k: 0, premier });
    s.partie += 1;
    s.version += 1;
}

/// Le joueur dont c'est le tour prend la carte i (déjà vérifiée) ; au dernier choix, la partie commence.
fn tirer_carte(s: &mut Salle, i: usize) {
    let fini = {
        let t = s.tirage.as_mut().unwrap();
        t.pris[i] = Some(t.a_qui());
        t.k += 1;
        t.k >= t.ordre.len()
    };
    if fini {
        let t = s.tirage.take().unwrap();
        s.decks = [Some(t.deck(0)), Some(t.deck(1))];
        s.premier = Some(t.premier);
        s.dernier_premier = None;
        demarrer(s);
    }
}

fn tirer_api(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let mut s = verrou(&sa);
    let moi = mes_sieges(&s, f.get("jeton").map(|x| x.as_str()).unwrap_or(""));
    if f.get("version").and_then(|x| x.parse().ok()) != Some(s.version) {
        return Err("action périmée".into());
    }
    let i: usize = f.get("carte").and_then(|x| x.parse().ok()).ok_or("carte manquante")?;
    let t = s.tirage.as_ref().ok_or("pas de tirage en cours")?;
    if !moi.contains(&t.a_qui()) {
        return Err("ce n'est pas à vous de choisir".into());
    }
    if !t.permis(t.a_qui(), i) {
        return Err("cette figure n'est plus disponible".into());
    }
    tirer_carte(&mut s, i);
    s.version += 1;
    s.activite = Instant::now();
    let rep = json_salle(&s, &moi, ctx);
    drop(s);
    lancer_pilote(&sa);
    Ok(rep)
}

// ------------------------------------------------------------------ casse-têtes
fn enigmes() -> &'static Vec<casse::Enigme> {
    static E: std::sync::OnceLock<Vec<casse::Enigme>> = std::sync::OnceLock::new();
    E.get_or_init(|| casse::lire(casse::TEXTE))
}

fn json_enigmes() -> String {
    let v: Vec<String> = enigmes()
        .iter()
        .map(|e| {
            format!(
                "{{\"id\":{},\"titre\":\"{}\",\"but\":\"{}\",\"niveau\":{},\"deck\":[{}]}}",
                e.id,
                esc(&e.titre),
                if e.but == casse::But::Gagner { "gagner" } else { "survivre" },
                e.niveau,
                e.decks[0].iter().map(|&i| format!("\"{}\"", NOMS[i as usize])).collect::<Vec<_>>().join(",")
            )
        })
        .collect();
    format!("[{}]", v.join(","))
}

fn installer_enigme(s: &mut Salle, e: &casse::Enigme, statut: Statut, solution: VecDeque<String>) {
    let jeu = e.jeu();
    s.taille = e.taille;
    s.decks = [Some(e.decks[0].clone()), Some(e.decks[1].clone())];
    let bots = vec![];
    s.etat = Some(Etat {
        initial: jeu.clone(),
        jeu,
        bots,
        journal: vec![],
        derniers: [vec![], vec![]],
        dernier_tour: [-1, -1],
        fichier: String::new(), // les casse-têtes ne servent pas à l'apprentissage
        fin_ecrite: true,
        decks: e.decks.to_vec(),
        abandon: false,
        histo: vec![],
        textes: vec![],
    });
    s.enigme = Some(EtatEnigme { e: e.clone(), statut, solution });
    s.partie += 1;
    s.version += 1;
    s.activite = Instant::now();
}

/// Après une action dans un casse-tête : est-ce gagné, perdu, ou faut-il continuer ?
fn juger_enigme(s: &mut Salle) {
    let (Some(x), Some(e)) = (s.enigme.as_mut(), s.etat.as_ref()) else { return };
    let demo = x.statut == Statut::Demo;
    let tour_passe = e.jeu.fini() || e.jeu.tour_n != e.initial.tour_n;
    if !tour_passe {
        return;
    }
    x.statut = match x.e.but {
        _ if demo => Statut::DemoFinie,
        _ if e.jeu.gagnant == Some(0) => Statut::Reussi,
        casse::But::Gagner => Statut::Rate,
        casse::But::Survivre if e.jeu.fini() => Statut::Rate,
        casse::But::Survivre => {
            if casse::menace(&e.jeu, casse::LIMITE) == Some(true) {
                Statut::Riposte
            } else {
                Statut::Reussi
            }
        }
    };
}

/// Un pas automatique : la suite de la solution, ou la riposte gagnante de l'adversaire.
fn pas_enigme(s: &mut Salle) {
    let Some(x) = s.enigme.as_mut() else { return };
    let Some(e) = s.etat.as_mut() else { return };
    let a = match x.statut {
        Statut::Demo => x.solution.pop_front().and_then(|t| trouver(&e.jeu, &t)),
        Statut::Riposte if e.jeu.decideur() == Some(e.jeu.joueur) => casse::Solveur::nouveau(&e.jeu, casse::LIMITE).coup(&e.jeu),
        Statut::Riposte => e.jeu.actions_legales().pop(), // (un bouclier n'y changera rien)
        _ => None,
    };
    match a {
        Some(a) => {
            let p = e.jeu.decideur().unwrap();
            appliquer(e, &a, false);
            let _ = p;
            if x.statut == Statut::Riposte {
                if e.jeu.fini() {
                    x.statut = Statut::Rate;
                }
            } else {
                juger_enigme(s);
            }
        }
        None => x.statut = if x.statut == Statut::Demo { Statut::DemoFinie } else { Statut::Rate },
    }
}

/// Ouvre un casse-tête (dans la salle déjà ouverte s'il y en a une), ou le recommence.
fn enigme_api(ctx: &Contexte, f: &HashMap<String, String>, solution: bool) -> Result<String, String> {
    let id: usize = f.get("id").and_then(|x| x.parse().ok()).ok_or("casse-tête manquant")?;
    let e = enigmes().iter().find(|e| e.id == id).ok_or("ce casse-tête n'existe pas")?;
    let k: usize = f.get("k").and_then(|x| x.parse().ok()).unwrap_or(0);
    let (statut, suite) = if solution { (Statut::Demo, e.solutions[k % e.solutions.len()].iter().cloned().collect()) } else { (Statut::EnCours, VecDeque::new()) };
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    if let Ok(sa) = trouver_salle(ctx, f.get("salle").map(|x| x.as_str()).unwrap_or("")) {
        let mut s = verrou(&sa);
        if s.enigme.is_some() && mes_sieges(&s, &jeton) == vec![0] {
            installer_enigme(&mut s, e, statut, suite);
            let rep = json_salle(&s, &[0], ctx);
            drop(s);
            lancer_pilote(&sa);
            return Ok(rep);
        }
    }
    let jeton = jeton_neuf();
    let mut s = salle_neuve();
    s.jetons[0] = empreinte(&jeton);
    s.pseudos = [pseudo_propre(f.get("nom").map(|x| x.as_str()).unwrap_or(""), "Joueur"), "Adversaire".into()];
    s.bot[1] = true;
    s.presents = [true, true];
    s.prets = [true, true];
    installer_enigme(&mut s, e, statut, suite);
    inscrire(ctx, s, &[0], Some(&jeton))
}

// ------------------------------------------------------------------ sauvegarde et reprise
/// La partie en cours, en texte : de quoi la reprendre plus tard, ou sur un serveur qui a redémarré.
fn sauvegarde(s: &Salle, moi: &[u8]) -> String {
    let Some(e) = &s.etat else { return String::new() };
    let mode = |b: bool| if b { "bot" } else { "humain" };
    let r = &e.initial.regles;
    let mut t = entete(s.taille, s.taille, e.initial.premier, &e.decks, &[mode(s.bot[0]), mode(s.bot[1])], r.premier_ferme, r.auto_passer, r.version(), &s.niv);
    t.push_str(&format!("N {}\t{}\n", s.pseudos[0].replace('\t', " "), s.pseudos[1].replace('\t', " ")));
    t.push_str(&format!(
        "S code={} prof={} appris={} coul={},{} manches={} moi={} h0={} h1={}\n",
        s.code,
        s.prof,
        s.appris as u8,
        s.coul[0],
        s.coul[1],
        s.nb_manches,
        if moi.len() == 2 { "01".to_string() } else { moi.first().map(|m| m.to_string()).unwrap_or_default() },
        s.jetons[0],
        s.jetons[1]
    ));
    for ((p, _, h), txt) in e.histo.iter().zip(&e.textes) {
        t.push_str(&format!("C {} {} {}\n", p, if *h { "h" } else { "b" }, txt));
    }
    if e.jeu.fini() {
        t.push_str(&match (e.abandon, e.jeu.gagnant) {
            (true, Some(g)) => format!("F abandon:{}\n", 1 - g),
            (_, Some(g)) => format!("F gagnant:{}\n", g),
            _ => "F nulle\n".to_string(),
        });
    }
    t
}

/// Rejoue une partie sauvegardée dans une salle.
fn rejouer(s: &mut Salle, p: &Partie) -> Result<(), String> {
    if !(8..=20).contains(&p.rows) || p.cols != p.rows || p.premier > 1 || p.coups.len() > 6000 || p.decks.iter().any(|d| d.is_empty()) {
        return Err("ce fichier ne contient pas une partie valable".into());
    }
    s.taille = p.rows;
    s.niv = [p.niv[0].clamp(0, 10), p.niv[1].clamp(0, 10)];
    s.pf = p.pf;
    s.decks = [Some(p.decks[0].clone()), Some(p.decks[1].clone())];
    demarrer_avec(s, p.premier, p.regles());
    let e = s.etat.as_mut().unwrap();
    for (k, (j, humain, t)) in p.coups.iter().enumerate() {
        let a = trouver(&e.jeu, t).filter(|_| e.jeu.decideur() == Some(*j)).ok_or(format!("ce fichier est abîmé : le coup n° {} est impossible", k + 1))?;
        appliquer(e, &a, *humain);
    }
    if let Some(q) = p.fin.strip_prefix("abandon:").and_then(|x| x.parse::<u8>().ok()) {
        if !e.jeu.fini() && q < 2 {
            e.jeu.gagnant = Some(1 - q);
            e.abandon = true;
            e.fin_ecrite = true;
            ajouter(&e.fichier, &format!("F abandon:{}\n", q));
        }
    }
    Ok(())
}

/// Reprend une partie à partir de son texte.
///  - avec le jeton du joueur : le serveur avait perdu la salle (ou pris du retard), on la remet à jour ;
///  - sans jeton : un fichier téléchargé est rouvert dans une nouvelle salle.
fn restaurer(ctx: &Contexte, f: &HashMap<String, String>) -> Result<String, String> {
    let p = lire_texte(f.get("partie").map(|x| x.as_str()).unwrap_or("")).ok_or("ce fichier ne contient pas une partie du Jeu de la Perm")?;
    let get = |k: &str| p.salle.get(k).cloned().unwrap_or_default();
    let bot = [p.modes.first().map_or(false, |m| m == "bot"), p.modes.get(1).map_or(false, |m| m == "bot")];
    if bot[0] && bot[1] {
        return Err("cette partie n'a pas de joueur humain".into());
    }
    let jeton = f.get("jeton").cloned().unwrap_or_default();
    let h = [get("h0"), get("h1")];
    let solo = bot[0] || bot[1] || (h[0] == h[1] && !h[0].is_empty()) || get("moi") == "01";
    let mut s = salle_neuve();
    s.bot = bot;
    s.prof = get("prof").parse().unwrap_or(1).clamp(1, ctx.prof_max);
    s.appris = get("appris") == "1" && !ctx.nuage;
    s.nb_manches = get("manches").parse().unwrap_or(1u32).saturating_sub(1).min(10_000);
    if let Some((a, b)) = get("coul").split_once(',') {
        s.coul = [a.parse().unwrap_or(0) % NB_COULEURS, b.parse().unwrap_or(1) % NB_COULEURS];
    }
    for i in 0..2 {
        s.pseudos[i] = pseudo_propre(p.pseudos.get(i).map(|x| x.as_str()).unwrap_or(""), if bot[i] { "Bot" } else { "Joueur" });
    }
    s.presents = [true, true];
    s.prets = [true, true];
    if !jeton.is_empty() {
        // ---- remise à jour d'une salle connue
        let code: String = get("code").chars().filter(|c| c.is_ascii_alphanumeric()).take(5).collect::<String>().to_uppercase();
        let e = empreinte(&jeton);
        let moi: Vec<u8> = (0..2u8).filter(|&i| h[i as usize] == e).collect();
        if moi.is_empty() || code.len() != 5 {
            return Err("cette sauvegarde n'est pas la vôtre".into());
        }
        if let Ok(sa) = trouver_salle(ctx, &code) {
            let mut v = verrou(&sa);
            let m2 = mes_sieges(&v, &jeton);
            if m2.is_empty() {
                return Err("cette salle appartient à une autre partie".into());
            }
            // seul : la version du navigateur fait foi. À deux : seulement si elle prolonge celle du serveur.
            let avance = v.etat.as_ref().map_or(true, |x| {
                !x.jeu.fini() && x.textes.len() < p.coups.len() && x.textes.iter().zip(&p.coups).all(|(a, b)| a.trim_end() == b.2.trim_end()) && x.decks == p.decks
            });
            if solo || avance {
                let (code, jetons, inst) = (v.code.clone(), v.jetons.clone(), v.inst);
                let (version, partie, pilote) = (v.version, v.partie, v.pilote);
                rejouer(&mut s, &p)?;
                s.code = code;
                s.jetons = jetons;
                s.inst = inst;
                s.version += version + 1;
                s.partie += partie + 1;
                s.pilote = pilote;
                s.vu = v.vu;
                *v = s;
            }
            let rep = json_salle(&v, &m2, ctx);
            drop(v);
            lancer_pilote(&sa);
            return Ok(rep);
        }
        rejouer(&mut s, &p)?;
        s.code = code;
        s.jetons = h;
        return inscrire(ctx, s, &moi, None);
    }
    // ---- fichier rouvert
    if !p.fin.is_empty() {
        return Err("cette partie est terminée : il n'y a rien à reprendre".into());
    }
    rejouer(&mut s, &p)?;
    let jeton = jeton_neuf();
    let e = empreinte(&jeton);
    let moi: Vec<u8> = if bot[0] {
        vec![1]
    } else if bot[1] {
        vec![0]
    } else if solo {
        vec![0, 1]
    } else {
        vec![if get("moi") == "1" { 1 } else { 0 }]
    };
    for &m in &moi {
        s.jetons[m as usize] = e.clone();
    }
    for i in 0..2u8 {
        if !moi.contains(&i) && !bot[i as usize] {
            s.presents[i as usize] = false; // l'ami revient avec le nouveau code
        }
    }
    inscrire(ctx, s, &moi, Some(&jeton))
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
    let premier = match (s.dernier_premier, s.premier) {
        (Some(d), _) => 1 - d, // revanche : on alterne
        (None, Some(p)) => p,
        (None, None) => (alea_u64() % 2) as u8,
    };
    let mut regles = Regles::default();
    regles.premier_ferme = s.pf;
    regles.auto_passer = true;
    demarrer_avec(s, premier, regles);
}

fn demarrer_avec(s: &mut Salle, premier: u8, regles: Regles) {
    let decks: Vec<Vec<u8>> = s.decks.iter().map(|d| d.clone().unwrap()).collect();
    s.nb_manches += 1;
    s.dernier_premier = Some(premier);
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
    let stamp = (epoque_ms() / 1000.0) as u64;
    let fichier = format!("{}/partie-{}-{}-{}.txt", DOSSIER, stamp, s.code, s.nb_manches);
    let mode_txt = |b: bool| if b { "bot" } else { "humain" };
    ajouter(&fichier, &entete(s.taille, s.taille, premier, &decks, &[mode_txt(s.bot[0]), mode_txt(s.bot[1])], regles.premier_ferme, regles.auto_passer, regles.version(), &s.niv));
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
        textes: vec![],
    });
    s.partie += 1;
    s.version += 1;
}

// ------------------------------------------------------------------ actions de l'API
fn mes_sieges(s: &Salle, jeton: &str) -> Vec<u8> {
    if jeton.is_empty() {
        return vec![];
    }
    let e = empreinte(jeton);
    (0..2u8).filter(|&i| s.jetons[i as usize] == e).collect()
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
    let mut s = salle_neuve();
    s.taille = taille;
    s.premier = premier;
    s.prof = prof;
    s.appris = appris;
    s.pf = get("pf", "1") != "0";
    s.niv = [get("niv0", "0").parse().unwrap_or(0i32).clamp(0, 10), get("niv1", "0").parse().unwrap_or(0i32).clamp(0, 10)];
    let tirage: Option<usize> = get("tirage", "").parse().ok().map(|n: usize| n.clamp(1, (NOMS.len() - 1) / 2));
    s.tirage_n = tirage;
    {
        let c0: u8 = get("coul0", "0").parse().unwrap_or(0) % NB_COULEURS;
        let mut c1: u8 = get("coul1", "1").parse().unwrap_or(1) % NB_COULEURS;
        if c1 == c0 {
            c1 = (c0 + 1) % NB_COULEURS;
        }
        s.coul = [c0, c1];
    }
    match adversaire.as_str() {
        "ami" => {
            s.jetons[siege] = empreinte(&jeton);
            s.pseudos[siege] = nom;
            s.pseudos[1 - siege] = "(en attente)".into();
            s.presents[siege] = true;
            s.prets[siege] = true;
            if tirage.is_none() {
                s.decks[siege] = Some(lire_deck(&get(&format!("deck{}", siege), ""))?);
                // decks équilibrés : celui de l'ami est déjà choisi, la partie commencera dès qu'il arrive
                let lui = get(&format!("deck{}", 1 - siege), "");
                if !lui.is_empty() {
                    s.decks[1 - siege] = Some(lire_deck(&lui)?);
                }
            }
        }
        "bot" | "ecran" => {
            if tirage.is_none() {
                s.decks = [Some(lire_deck(&get("deck0", ""))?), Some(lire_deck(&get("deck1", ""))?)];
            }
            s.presents = [true, true];
            s.prets = [true, true];
            if adversaire == "bot" {
                s.bot[1 - siege] = true;
                s.jetons[siege] = empreinte(&jeton);
                s.pseudos[siege] = nom;
                s.pseudos[1 - siege] = "Bot".into();
            } else {
                s.jetons = [empreinte(&jeton), empreinte(&jeton)];
                s.pseudos = [format!("{} (J1)", nom), format!("{} (J2)", nom)];
                if nom == "Joueur" {
                    s.pseudos = ["Joueur 1".into(), "Joueur 2".into()];
                }
            }
            match tirage {
                Some(n) => commencer_tirage(&mut s, n),
                None => demarrer(&mut s),
            }
        }
        _ => return Err("adversaire inconnu".into()),
    }
    let moi = mes_sieges(&s, &jeton);
    inscrire(ctx, s, &moi, Some(&jeton))
}

fn salle_neuve() -> Salle {
    Salle {
        code: String::new(),
        inst: alea_u64(),
        jetons: [String::new(), String::new()],
        pseudos: [String::new(), String::new()],
        bot: [false, false],
        presents: [false, false],
        prets: [false, false],
        decks: [None, None],
        taille: 12,
        premier: None,
        prof: 1,
        appris: false,
        version: 1,
        etat: None,
        activite: Instant::now(),
        vu: [None, None],
        dernier_premier: None,
        pf: true,
        nb_manches: 0,
        niv: [0, 0],
        pilote: false,
        partie: 0,
        prochaine: Instant::now(),
        tirage_n: None,
        tirage: None,
        enigme: None,
        coul: [0, 1],
    }
}

/// Ajoute une salle au serveur (avec un code neuf si elle n'en a pas) et répond son état.
fn inscrire(ctx: &Contexte, mut s: Salle, moi: &[u8], jeton: Option<&str>) -> Result<String, String> {
    let mut salles = verrou(&ctx.salles);
    // ménage AVANT de compter : sinon un serveur plein de salles abandonnées le resterait
    salles.retain(|_, v| {
        v.try_lock().map(|g| g.activite.elapsed() <= Duration::from_secs(if g.enigme.is_some() { 2 } else { 12 } * 3600)).unwrap_or(true)
    });
    if salles.len() >= MAX_SALLES {
        return Err("Le serveur est plein pour l'instant, réessayez plus tard.".into());
    }
    if s.code.is_empty() {
        s.code = code_neuf(&salles);
    } else if salles.contains_key(&s.code) {
        return Err("Conflit de code de salle, réessayez.".into());
    }
    let mut rep = json_salle(&s, moi, ctx);
    if let Some(j) = jeton {
        rep.pop(); // enlève '}' final
        rep.push_str(&format!(",\"jeton\":\"{}\"}}", j));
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
    s.jetons[i] = empreinte(&jeton);
    s.pseudos[i] = nom;
    s.presents[i] = true;
    if s.etat.is_none() && s.presents[1 - i] {
        if let Some(n) = s.tirage_n {
            s.prets = [true, true];
            commencer_tirage(&mut s, n);
        } else if s.decks[i].is_some() && s.prets[1 - i] {
            s.prets[i] = true; // decks équilibrés, déjà choisis
            demarrer(&mut s);
        }
    }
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
    if let Some(n) = s.tirage_n {
        commencer_tirage(&mut s, n);
    }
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
    if s.enigme.as_ref().map_or(false, |x| x.statut != Statut::EnCours) {
        return Err("ce casse-tête est terminé".into());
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
    juger_enigme(&mut s);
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
    #[cfg(target_arch = "wasm32")]
    avancer_local(&mut s);
    let v: u64 = q.get("v").and_then(|x| x.parse().ok()).unwrap_or(0);
    let co: Vec<String> = (0..2).map(|i| (s.vu[i].map(|t| t.elapsed().as_secs() < 8).unwrap_or(false) || s.bot[i]).to_string()).collect();
    let meme = q.get("inst").map_or(true, |x| *x == format!("{:x}", s.inst));
    if v == s.version && q.get("v").is_some() && meme {
        return Ok(format!("{{\"inchange\":true,\"co\":[{}]}}", co.join(",")));
    }
    Ok(json_salle(&s, &moi, ctx))
}

pub fn texte_partie(ctx: &Contexte, q: &HashMap<String, String>) -> Result<String, String> {
    let sa = trouver_salle(ctx, q.get("salle").map(|x| x.as_str()).unwrap_or(""))?;
    let s = verrou(&sa);
    let moi = mes_sieges(&s, q.get("jeton").map(|x| x.as_str()).unwrap_or(""));
    if moi.is_empty() {
        return Err("accès refusé".into());
    }
    s.etat.as_ref().ok_or("pas de partie")?;
    Ok(sauvegarde(&s, &moi))
}

pub fn exporter_tout(ctx: &Contexte, q: &HashMap<String, String>) -> Result<String, String> {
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

// ------------------------------------------------------------------ aiguillage (commun au serveur et au navigateur)
/// Répond à une demande JSON ; None si l'adresse n'existe pas.
pub fn api_json(ctx: &Contexte, methode: &str, chemin: &str, q: &HashMap<String, String>, f: &HashMap<String, String>) -> Option<Result<String, String>> {
    Some(match (methode, chemin) {
        ("GET", "/api/etat") => etat_api(ctx, q),
        ("GET", "/api/figures") => Ok(json_figures()),
        ("GET", "/api/enigmes") => Ok(json_enigmes()),
        ("GET", "/api/decks") => Ok(json_decks()),
        ("POST", "/api/creer") => creer(ctx, f),
        ("POST", "/api/rejoindre") => rejoindre(ctx, f),
        ("POST", "/api/pret") => pret(ctx, f),
        ("POST", "/api/revanche") => revanche(ctx, f),
        ("POST", "/api/annuler") => annuler_api(ctx, f),
        ("POST", "/api/abandon") => abandonner(ctx, f),
        ("POST", "/api/jouer") => jouer_api(ctx, f),
        ("POST", "/api/tirer") => tirer_api(ctx, f),
        ("POST", "/api/enigme") => enigme_api(ctx, f, false),
        ("POST", "/api/solution") => enigme_api(ctx, f, true),
        ("POST", "/api/restaurer") => restaurer(ctx, f),
        _ => return None,
    })
}

fn json_decks() -> String {
    let d = |d: &Vec<u8>| format!("[{}]", d.iter().map(|&i| format!("\"{}\"", NOMS[i as usize])).collect::<Vec<_>>().join(","));
    let v: Vec<String> = decks::equilibres().iter().map(|n| format!("[{}]", n.iter().map(d).collect::<Vec<_>>().join(","))).collect();
    format!("[{}]", v.join(","))
}

/// Une demande venue de la page elle-même (jeu hors connexion) : « MÉTHODE\nadresse\ncorps ».
#[cfg(any(target_arch = "wasm32", test))]
pub fn demande_locale(ctx: &Contexte, t: &str) -> String {
    let mut it = t.splitn(3, '\n');
    let (m, u, corps) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
    let (chemin, requete) = u.split_once('?').unwrap_or((u, ""));
    match api_json(ctx, m, chemin, &formulaire(requete), &formulaire(corps)) {
        Some(Ok(s)) => s,
        Some(Err(e)) => format!("{{\"erreur\":\"{}\"}}", esc(&e)),
        None => "{\"erreur\":\"introuvable\"}".into(),
    }
}

#[cfg(any(target_arch = "wasm32", test))]
impl Contexte {
    pub fn local() -> Contexte {
        Contexte { salles: Mutex::new(HashMap::new()), nuage: true, cle_admin: None, prof_max: 2 }
    }
}

pub fn attendre_entree() {
    println!("Appuyez sur Entrée pour fermer cette fenêtre.");
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn champ(r: &str, k: &str) -> String {
        let i = r.find(&format!("\"{}\":", k)).unwrap_or_else(|| panic!("{} absent de {}", k, &r[..r.len().min(300)])) + k.len() + 3;
        let t = &r[i..];
        if let Some(t) = t.strip_prefix('"') {
            let mut o = String::new();
            let mut it = t.chars();
            while let Some(c) = it.next() {
                match c {
                    '"' => break,
                    '\\' => o.push(match it.next().unwrap() { 'n' => '\n', c => c }),
                    c => o.push(c),
                }
            }
            o
        } else {
            t.split(|c| ",}]".contains(c)).next().unwrap().to_string()
        }
    }
    fn code(t: &str) -> String {
        t.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{:02X}", b) }).collect()
    }
    fn post(c: &Contexte, u: &str, corps: &str) -> String {
        demande_locale(c, &format!("POST\n{}\n{}", u, corps))
    }
    const DECKS: &str = "deck0=angle,ligne,resa_fig,zigzag,rase&deck1=angle,ligne,resa_fig,zigzag,bord";

    /// Joue n coups sur une partie « même écran ».
    fn avancer(c: &Contexte, mut r: String, jeton: &str, n: usize) -> String {
        for k in 0..n {
            if champ(&r, "fini") == "true" {
                break;
            }
            let (salle, v) = (champ(&r, "salle"), champ(&r, "version"));
            let nb = r.matches("{\"i\":").count();
            r = post(c, "/api/jouer", &format!("salle={}&jeton={}&i={}&version={}", salle, jeton, (k * 37) % nb, v));
            assert!(!r.contains("erreur"), "{}", r);
        }
        r
    }

    #[test]
    fn une_partie_survit_au_redemarrage_du_serveur() {
        let c1 = Contexte::local();
        let r = post(&c1, "/api/creer", &format!("adversaire=ecran&{}", DECKS));
        let jeton = champ(&r, "jeton");
        let r = avancer(&c1, r, &jeton, 40);
        let texte = champ(&r, "sauve");
        assert!(!texte.contains(&jeton), "la sauvegarde ne contient pas le jeton");
        // nouveau serveur, vide : le navigateur renvoie sa copie
        let c2 = Contexte::local();
        let r2 = post(&c2, "/api/restaurer", &format!("jeton={}&partie={}", jeton, code(&texte)));
        for k in ["salle", "coups", "tour", "kind"] {
            assert_eq!(champ(&r, k), champ(&r2, k));
        }
        assert_eq!(champ(&r2, "sauve").lines().filter(|l| l.starts_with("C ")).count(), 40);
        // un autre joueur ne peut pas s'en emparer
        assert!(post(&c2, "/api/restaurer", &format!("jeton=faux&partie={}", code(&texte))).contains("erreur"));
        // des coups joués hors connexion remontent vers le premier serveur
        let r3 = avancer(&c2, r2, &jeton, 15);
        let r4 = post(&c1, "/api/restaurer", &format!("jeton={}&partie={}", jeton, code(&champ(&r3, "sauve"))));
        assert_eq!(champ(&r4, "coups"), "55");
    }

    #[test]
    fn un_fichier_telecharge_se_rouvre() {
        let c = Contexte::local();
        let r = post(&c, "/api/creer", &format!("adversaire=ami&siege=0&premier=0&{}", DECKS));
        let (ja, salle) = (champ(&r, "jeton"), champ(&r, "salle"));
        let r = post(&c, "/api/rejoindre", &format!("salle={}&nom=Ami", salle)); // decks déjà choisis : ça commence
        assert_eq!(champ(&r, "phase"), "jeu");
        let e = demande_locale(&c, &format!("GET\n/api/etat?salle={}&jeton={}\n", salle, ja));
        let e = avancer(&c, e, &ja, 1);
        let t = demande_locale(&c, &format!("GET\n/api/etat?salle={}&jeton={}\n", salle, ja));
        let texte = champ(&t, "sauve");
        let n = post(&c, "/api/restaurer", &format!("partie={}", code(&texte)));
        assert_ne!(champ(&n, "salle"), salle);
        assert_eq!(champ(&n, "coups"), champ(&e, "coups"));
        assert!(n.contains("\"presents\":[true,false]"), "l'ami doit revenir avec le nouveau code");
        let r = post(&c, "/api/rejoindre", &format!("salle={}&nom=Ami", champ(&n, "salle")));
        assert!(!r.contains("erreur") && champ(&r, "phase") == "jeu");
        assert!(post(&c, "/api/restaurer", "partie=n%27importe+quoi").contains("erreur"));
    }

    #[test]
    fn mega_tirage_complet() {
        let c = Contexte::local();
        let mut r = post(&c, "/api/creer", "adversaire=ecran&tirage=5&premier=0");
        let jeton = champ(&r, "jeton");
        assert!(r.contains("\"ordre\":[1,0,0,1,1,0,0,1,1,0]"));
        assert_eq!(r.split("\"cartes\":").nth(1).unwrap().split(']').next().unwrap().matches("\"angle\"").count(), 2);
        // le premier prend un angle, le suivant l'autre ; personne ne peut en prendre deux
        for (k, i) in [0usize, 1, 5, 6, 7, 8, 9, 10, 11, 12].iter().enumerate() {
            let t = post(&c, "/api/tirer", &format!("salle={}&jeton={}&carte={}&version={}", champ(&r, "salle"), jeton, i, champ(&r, "version")));
            assert!(!t.contains("erreur"), "choix {} : {}", k, t);
            if k == 0 {
                let deux = post(&c, "/api/tirer", &format!("salle={}&jeton={}&carte=0&version={}", champ(&t, "salle"), jeton, champ(&t, "version")));
                assert!(deux.contains("erreur"), "carte déjà prise");
            }
            r = t;
        }
        assert_eq!(champ(&r, "phase"), "jeu");
        assert_eq!(champ(&r, "premier"), "0");
        let decks = r.split("\"decks\":[").nth(1).unwrap().split("]]").next().unwrap();
        assert_eq!(decks.matches("\"angle\"").count(), 2);
        assert_eq!(decks.matches(',').count(), 9);
    }
}
