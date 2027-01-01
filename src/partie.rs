//! Enregistrement et relecture des parties (format texte, une ligne par décision).
//!   D lignes colonnes premier deck0 deck1 mode0 mode1
//!   C joueur h|b texte_de_l_action
//!   N pseudo0<TAB>pseudo1      (facultatif)
//!   U                          (annule le dernier coup)
//!   S clé=valeur …             (réglages de la salle, dans les parties sauvegardées pour être reprises)
//!   F gagnant:0|gagnant:1|nulle|abandon
//! Le 8e champ de D (pf1/pf0) dit si la règle « premier point fermé » s'appliquait (absent = non).

use crate::gabarits::NOMS;
use crate::jeu::*;

pub struct Partie {
    pub rows: i32,
    pub cols: i32,
    pub premier: u8,
    pub decks: Vec<Vec<u8>>,
    pub coups: Vec<(u8, bool, String)>, // joueur, humain, texte d'action
    pub fin: String,
    pub ap: bool,                       // passage automatique de la phase tactique
    pub pf: bool,                       // règle du premier point fermé en vigueur
    pub version: u8,                    // règles : 1 (avant le 28 décembre 2026), 2 (28 décembre), 3 (31 décembre), 4 (1er janvier 2027)
    pub niv: Vec<i32>,                  // niveaux de départ
    pub pseudos: Vec<String>,
    pub modes: Vec<String>,             // bot | humain
    pub salle: std::collections::HashMap<String, String>, // réglages de la salle (ligne S) : pour reprendre une partie
}

impl Partie {
    /// Les règles dans lesquelles la partie a été jouée.
    pub fn regles(&self) -> Regles {
        let mut r = match self.version {
            4 => Regles::default(),
            3 => Regles::v3(),
            2 => Regles::v2(),
            _ => Regles::anciennes(),
        };
        r.premier_ferme = self.pf;
        r.auto_passer = self.ap;
        r
    }
}

pub fn id_figure(n: &str) -> Option<u8> {
    NOMS.iter().position(|x| *x == n).map(|i| i as u8)
}

pub fn nouveau_jeu(rows: i32, cols: i32, premier: u8, decks: &[Vec<u8>], regles: Regles) -> Jeu {
    Jeu::new(decks.to_vec(), rows, cols, regles, premier)
}

pub fn entete(rows: i32, cols: i32, premier: u8, decks: &[Vec<u8>], modes: &[&str], pf: bool, ap: bool, version: u8, niv: &[i32]) -> String {
    let d: Vec<String> = decks.iter().map(|d| d.iter().map(|&i| NOMS[i as usize]).collect::<Vec<_>>().join(",")).collect();
    format!(
        "D {} {} {} {} {} {} {} {} {} v{} nv{},{}\n",
        rows, cols, premier, d[0], d[1], modes[0], modes[1], if pf { "pf1" } else { "pf0" }, if ap { "ap1" } else { "ap0" }, version, niv.get(0).copied().unwrap_or(0), niv.get(1).copied().unwrap_or(0)
    )
}

pub fn lire(chemin: &std::path::Path) -> Option<Partie> {
    lire_texte(&std::fs::read_to_string(chemin).ok()?)
}

pub fn lire_texte(t: &str) -> Option<Partie> {
    let mut p = Partie { rows: 12, cols: 12, premier: 0, decks: vec![], coups: vec![], fin: String::new(), ap: false, pf: false, version: 1, niv: vec![0, 0], pseudos: vec![], modes: vec![], salle: Default::default() };
    for l in t.lines() {
        if let Some(r) = l.strip_prefix("D ") {
            let v: Vec<&str> = r.split(' ').collect();
            if v.len() < 5 {
                return None;
            }
            p.rows = v[0].parse().ok()?;
            p.cols = v[1].parse().ok()?;
            p.premier = v[2].parse().ok()?;
            p.modes = v[5..].iter().take(2).map(|x| x.to_string()).collect();
            p.ap = v.get(8).map(|x| x.trim() == "ap1").unwrap_or(false);
            p.pf = v.get(7).map(|x| x.trim() == "pf1").unwrap_or(false);
            p.version = match v.get(9).map(|x| x.trim()) {
                Some("v4") => 4,
                Some("v3") => 3,
                Some("v2") => 2,
                _ => 1,
            };
            if let Some(x) = v.get(10).and_then(|x| x.trim().strip_prefix("nv")) {
                let n: Vec<i32> = x.split(',').filter_map(|y| y.parse().ok()).collect();
                if n.len() == 2 {
                    p.niv = n;
                }
            }
            for d in &v[3..5] {
                let mut ids = vec![];
                for n in d.split(',') {
                    ids.push(id_figure(n)?);
                }
                p.decks.push(ids);
            }
        } else if let Some(r) = l.strip_prefix("C ") {
            let mut it = r.splitn(3, ' ');
            let j: u8 = it.next()?.parse().ok()?;
            let h = it.next()? == "h";
            let a = it.next()?.trim_end().to_string();
            p.coups.push((j, h, a));
        } else if l.trim_end() == "U" {
            p.coups.pop(); // dernier coup annulé
        } else if let Some(r) = l.strip_prefix("N ") {
            p.pseudos = r.split('\t').map(|x| x.trim().to_string()).collect();
        } else if let Some(r) = l.strip_prefix("S ") {
            p.salle = r.split_whitespace().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        } else if let Some(r) = l.strip_prefix("F ") {
            p.fin = r.trim().to_string();
        }
    }
    if p.decks.len() == 2 {
        Some(p)
    } else {
        None
    }
}

/// Trouve l'action légale dont le texte correspond.
pub fn trouver(j: &Jeu, texte: &str) -> Option<Action> {
    j.actions_legales().into_iter().find(|a| j.texte_action(a).trim_end() == texte.trim_end())
}
