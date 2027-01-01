//! La partie réseau du serveur : lit les requêtes HTTP et renvoie la page, le moteur hors connexion ou l'API.

use crate::apprendre;
use crate::serveur::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const INDEX: &str = include_str!("index.html");
/// Le même jeu, compilé pour le navigateur (voir LISEZMOI-moteur.txt) : il prend le relais quand la connexion tombe.
const MOTEUR: &[u8] = include_bytes!("perm.wasm");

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
    if longueur > 1_000_000 {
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
        ("GET", "/perm.wasm") => repondre(&mut flux, "200 OK", "application/wasm", MOTEUR),
        ("GET", "/sw.js") => {
            let t = include_str!("sw.js").replace("@VERSION@", &format!("{:016x}", empreinte_page()));
            repondre(&mut flux, "200 OK", "text/javascript", t.as_bytes())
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
        (m, c) => match api_json(&ctx, m, c, &q, &f) {
            Some(r) => json_ou_erreur(&mut flux, r),
            None => repondre(&mut flux, "404 Not Found", "text/plain", "introuvable".as_bytes()),
        },
    }
}

/// Change dès que la page ou le moteur change : les navigateurs rafraîchissent alors leur copie.
fn empreinte_page() -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in INDEX.as_bytes().iter().chain(MOTEUR) {
        h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    h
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

fn boucle(ecoute: TcpListener, ctx: Arc<Contexte>) {
    for flux in ecoute.incoming() {
        if let Ok(f) = flux {
            let c = ctx.clone();
            std::thread::spawn(move || traiter(f, c));
        }
    }
}
