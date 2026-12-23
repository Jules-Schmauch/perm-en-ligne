//! Apprentissage par imitation : on règle les poids de l'évaluation pour que le bot
//! choisisse les coups que l'humain a joués dans les parties enregistrées.

use crate::bot::*;
use crate::jeu::*;
use crate::partie::*;

pub struct Echantillon {
    pub feats: Vec<Feat>,
    pub choisi: usize,
    pub kind: &'static str,
}

/// Extrait les décisions humaines d'une partie.
pub fn echantillons(p: &Partie, bot: &mut Bot, seulement_humains: bool) -> Vec<Echantillon> {
    let mut regles = Regles::default();
    regles.tours_max = None;
    regles.premier_ferme = p.pf;
    regles.auto_passer = p.ap;
    let mut j = nouveau_jeu(p.rows, p.cols, p.premier, &p.decks, regles);
    let mut res = vec![];
    for (joueur, humain, texte) in &p.coups {
        if j.fini() {
            break;
        }
        let a = match trouver(&j, texte) {
            Some(a) => a,
            None => {
                eprintln!("  coup illisible ou illégal : « {} » (partie ignorée à partir d'ici)", texte);
                break;
            }
        };
        debug_assert_eq!(j.decideur(), Some(*joueur));
        if *humain || !seulement_humains {
            let me = j.decideur().unwrap();
            let kind = j.pile.last().unwrap().nom();
            let mut cands = bot.candidats(&j);
            if !cands.contains(&a) {
                cands.push(a.clone());
            }
            let mut feats = vec![];
            let mut choisi = None;
            for c in &cands {
                if let Some(f) = bot.features_apres(&j, c, me) {
                    if *c == a {
                        choisi = Some(feats.len());
                    }
                    feats.push(f);
                }
            }
            if let Some(ch) = choisi {
                if feats.len() >= 2 {
                    res.push(Echantillon { feats, choisi: ch, kind });
                }
            }
        }
        j.jouer(&a);
    }
    res
}

pub fn par_type(w: &[f64], ech: &[Echantillon]) -> String {
    let mut noms: Vec<&str> = ech.iter().map(|e| e.kind).collect();
    noms.sort();
    noms.dedup();
    let mut s = String::new();
    for k in noms {
        let sous: Vec<&Echantillon> = ech.iter().filter(|e| e.kind == k).collect();
        let mut top1 = 0.0;
        for e in &sous {
            let sc: Vec<f64> = e.feats.iter().map(|f| produit(w, f)).collect();
            let c = sc[e.choisi];
            let sup = sc.iter().enumerate().filter(|(i, &x)| *i != e.choisi && x > c + 1e-9).count();
            let egal = sc.iter().enumerate().filter(|(i, &x)| *i != e.choisi && (x - c).abs() <= 1e-9).count();
            if sup == 0 {
                top1 += 1.0 / (1.0 + egal as f64);
            }
        }
        s.push_str(&format!("{} {:.0}% ({}) ; ", k, 100.0 * top1 / sous.len() as f64, sous.len()));
    }
    s
}

pub fn precision(w: &[f64], ech: &[Echantillon]) -> (f64, f64) {
    if ech.is_empty() {
        return (0.0, 0.0);
    }
    let (mut top1, mut top3) = (0.0, 0.0);
    for e in ech {
        let s: Vec<f64> = e.feats.iter().map(|f| produit(w, f)).collect();
        let sc = s[e.choisi];
        let sup = s.iter().enumerate().filter(|(i, &x)| *i != e.choisi && x > sc + 1e-9).count();
        let egal = s.iter().enumerate().filter(|(i, &x)| *i != e.choisi && (x - sc).abs() <= 1e-9).count();
        if sup == 0 {
            top1 += 1.0 / (1.0 + egal as f64); // égalité : on tire au sort entre les coups ex aequo
        }
        if sup < 3 {
            top3 += ((3 - sup) as f64 / (1.0 + egal as f64)).min(1.0);
        }
    }
    (top1 / ech.len() as f64, top3 / ech.len() as f64)
}

/// Régression « softmax » : on cherche les poids qui donnent la plus grande probabilité aux coups humains.
/// Les caractéristiques sont mises à la même échelle et les poids sont ramenés doucement vers ceux de départ.
pub fn entrainer(ech: &mut Vec<Echantillon>, w0: &[f64], iterations: usize, _graine: u64) -> Vec<f64> {
    let n = ech.len();
    if n == 0 {
        return w0.to_vec();
    }
    // échelle de chaque caractéristique : écart-type des différences entre options d'une même décision
    let mut s = vec![0.0f64; NF];
    let mut cnt = 0.0;
    for e in ech.iter() {
        let m = e.feats.len() as f64;
        for k in 0..NF {
            let moy: f64 = e.feats.iter().map(|f| f[k]).sum::<f64>() / m;
            s[k] += e.feats.iter().map(|f| (f[k] - moy).powi(2)).sum::<f64>();
        }
        cnt += m;
    }
    let actif: Vec<bool> = s.iter().map(|x| x / cnt > 1e-9).collect();
    for k in 0..NF {
        s[k] = if actif[k] { (s[k] / cnt).sqrt() } else { 1.0 };
    }
    // température : écart typique entre les valeurs de départ des options
    let mut ecarts: Vec<f64> = ech
        .iter()
        .map(|e| {
            let b: Vec<f64> = e.feats.iter().map(|f| produit(w0, f)).collect();
            let m = b.iter().sum::<f64>() / b.len() as f64;
            (b.iter().map(|x| (x - m).powi(2)).sum::<f64>() / b.len() as f64).sqrt()
        })
        .filter(|x| *x > 1e-9)
        .collect();
    ecarts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let t = if ecarts.is_empty() { 1.0 } else { ecarts[ecarts.len() / 2].max(1e-6) };
    let base: Vec<Vec<f64>> = ech.iter().map(|e| e.feats.iter().map(|f| produit(w0, f) / t).collect()).collect();
    let mut u = vec![0.0f64; NF];
    let (mut m1, mut m2) = (vec![0.0f64; NF], vec![0.0f64; NF]);
    let lambda = 0.02 + 30.0 / n as f64; // peu de données : on reste proche des poids de départ
    let (b1, b2, lr) = (0.9f64, 0.999f64, 0.03f64);
    for it in 1..=iterations {
        let mut g = vec![0.0f64; NF];
        for (si, e) in ech.iter().enumerate() {
            let z: Vec<f64> = (0..e.feats.len())
                .map(|i| base[si][i] + (0..NF).map(|k| u[k] * e.feats[i][k] / s[k]).sum::<f64>())
                .collect();
            let zm = z.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let ex: Vec<f64> = z.iter().map(|x| (x - zm).exp()).collect();
            let tot: f64 = ex.iter().sum();
            for i in 0..e.feats.len() {
                let d = ex[i] / tot - if i == e.choisi { 1.0 } else { 0.0 };
                for k in 0..NF {
                    g[k] += d * e.feats[i][k] / s[k];
                }
            }
        }
        for k in 0..NF {
            g[k] = g[k] / n as f64 + lambda * u[k];
            if !actif[k] {
                g[k] = 0.0;
            }
            m1[k] = b1 * m1[k] + (1.0 - b1) * g[k];
            m2[k] = b2 * m2[k] + (1.0 - b2) * g[k] * g[k];
            let h1 = m1[k] / (1.0 - b1.powi(it as i32));
            let h2 = m2[k] / (1.0 - b2.powi(it as i32));
            u[k] -= lr * h1 / (h2.sqrt() + 1e-8);
        }
    }
    (0..NF).map(|k| w0[k] + t * u[k] / s[k]).collect()
}

pub fn apprendre(dossier: &str, entree: Option<&str>, sortie: &str, epoques: usize) -> String {
    let mut rapport = String::new();
    macro_rules! println { ($($t:tt)*) => {{ let l = format!($($t)*); rapport.push_str(&l); rapport.push('\n'); }} }
    let w0 = entree.and_then(lire_poids).unwrap_or_else(poids_defaut);
    let mut fichiers: Vec<_> = match std::fs::read_dir(dossier) {
        Ok(r) => r.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|x| x == "txt").unwrap_or(false)).collect(),
        Err(_) => {
            println!("Dossier introuvable : {}", dossier);
            return rapport;
        }
    };
    fichiers.sort();
    let mut bot = Bot::new(w0.clone(), 1, 1);
    let mut apprentissage: Vec<Echantillon> = vec![];
    let mut validation: Vec<Echantillon> = vec![];
    let mut parties = 0;
    let mut ignores = 0;
    let total = fichiers.len();
    for (i, f) in fichiers.iter().enumerate() {
        let p = match lire(f) {
            Some(p) => p,
            None => {
                ignores += 1;
                continue;
            }
        };
        let e = echantillons(&p, &mut bot, true);
        if e.is_empty() {
            ignores += 1;
            continue;
        }
        parties += 1;
        // une partie sur cinq sert à vérifier qu'on n'apprend pas par cœur
        if i % 5 == 4 && total >= 5 {
            validation.extend(e);
        } else {
            apprentissage.extend(e);
        }
    }
    println!("{} parties lues ({} ignorées), {} décisions humaines pour apprendre, {} pour vérifier", parties, ignores, apprentissage.len(), validation.len());
    if apprentissage.is_empty() {
        println!("Rien à apprendre : jouez d'abord des parties avec au moins un joueur humain.");
        return rapport;
    }
    {
        let hasard: f64 = apprentissage.iter().map(|e| 1.0 / e.feats.len() as f64).sum::<f64>() / apprentissage.len() as f64;
        let nuls = apprentissage.iter().filter(|e| e.feats.iter().all(|f| f.iter().zip(e.feats[0].iter()).all(|(x, y)| (x - y).abs() < 1e-12))).count();
        println!("Repère : au hasard on retrouverait {:.1} % des coups ; {:.1} % des décisions n'ont aucune différence mesurable entre les options", hasard * 100.0, 100.0 * nuls as f64 / apprentissage.len() as f64);
    }
    if apprentissage.len() < 400 {
        println!("ATTENTION : seulement {} décisions humaines. C'est peu : le bot ne change que très peu son style tant qu'il n'a pas vu plus de parties (visez 20 parties ou davantage).", apprentissage.len());
    }
    let (a1, a3) = precision(&w0, &apprentissage);
    println!("Avant : le bot retrouve {:.1} % de vos coups (dans ses 3 premiers choix : {:.1} %)", a1 * 100.0, a3 * 100.0);
    if !validation.is_empty() {
        let (v1, v3) = precision(&w0, &validation);
        println!("        sur les parties mises de côté : {:.1} % (3 premiers : {:.1} %)", v1 * 100.0, v3 * 100.0);
    }
    println!("Avant, par type de décision : {}", par_type(&w0, &apprentissage));
    let w = entrainer(&mut apprentissage, &w0, epoques, 5);
    let (b1, b3) = precision(&w, &apprentissage);
    println!("Après : {:.1} % (3 premiers : {:.1} %)", b1 * 100.0, b3 * 100.0);
    if !validation.is_empty() {
        let (v1, v3) = precision(&w, &validation);
        println!("        sur les parties mises de côté : {:.1} % (3 premiers : {:.1} %)", v1 * 100.0, v3 * 100.0);
    }
    println!("Après, par type de décision : {}", par_type(&w, &apprentissage));
    ecrire_poids(sortie, &w);
    println!("Poids écrits dans {}", sortie);
    let mut diffs: Vec<(f64, usize)> = (0..NF).map(|k| (((w[k] - w0[k]) / (0.5 * w0[k].abs()).max(1.5)).abs(), k)).collect();
    diffs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("Ce qui a le plus changé :");
    for (_, k) in diffs.iter().take(6) {
        println!("  {:<28} {:>10.2} -> {:>10.2}", nom_feature(*k), w0[*k], w[*k]);
    }
    rapport
}
