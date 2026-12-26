//! Doublons probables (FR-STD-003, UX-STD-07). Deux fiches se ressemblent quand
//! leurs noms sont proches (accents, ordre, post-nom omis, une ou deux lettres)
//! et qu'autre chose les rapproche : une date de naissance voisine, un tuteur ou
//! un téléphone commun. Rien n'est bloqué ni fusionné : l'école compare, décide,
//! et peut écarter une paire.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::Controle;
use crate::eleves::{eleves_couverts, lignes_des_eleves};

/// Lettres à corriger au plus pour que deux noms désignent la même personne.
const CORRECTIONS_MAX: usize = 2;
/// D'une fin de mois au début du suivant, une date mal lue garde sa semaine.
const JOURS_VOISINS: i64 = 7;

/// Personne à comparer aux élèves de l'école.
#[derive(Debug, Clone, Default)]
pub struct Candidat {
    /// Fiche déjà enregistrée : elle n'est pas son propre doublon.
    pub eleve: Option<Uuid>,
    /// Nom, post-nom et prénom, normalisés par `cle_recherche`.
    pub nom: String,
    pub genre: Option<String>,
    pub naissance: Option<NaiveDate>,
    /// Ses tuteurs : identifiant d'une fiche existante, ou nom normalisé.
    pub tuteurs: Vec<String>,
    /// Ses numéros et ceux de ses tuteurs, au format international.
    pub telephones: Vec<String>,
}

/// Élève qui ressemble au candidat, avec ce qui les rapproche.
#[derive(Debug, Clone)]
pub struct Ressemblance {
    pub eleve: Uuid,
    pub motifs: Vec<&'static str>,
    rang: Rang,
}

/// Du plus ressemblant au moins : lettres à corriger, mots omis, date.
type Rang = (usize, usize, u8);

/// Fiche prête à être comparée ; un import compare aussi ses lignes entre elles.
pub struct Fiche {
    eleve: Option<Uuid>,
    archivee: bool,
    mots: Vec<Vec<char>>,
    /// Lettres présentes dans le nom, une par bit : écarte d'un coup les noms
    /// sans rapport.
    lettres: u32,
    genre: Option<String>,
    naissance: Option<NaiveDate>,
    tuteurs: Vec<String>,
    telephones: Vec<String>,
}

impl From<Candidat> for Fiche {
    fn from(candidat: Candidat) -> Self {
        let mots: Vec<Vec<char>> = candidat
            .nom
            .split_whitespace()
            .map(|mot| mot.chars().collect())
            .collect();
        let lettres = mots.iter().flatten().fold(0_u32, |bits, lettre| {
            let rang = match lettre {
                'a'..='z' => u32::from(*lettre) - u32::from('a'),
                // Chiffres et autres alphabets partagent les derniers bits.
                autre => 26 + u32::from(*autre) % 6,
            };
            bits | (1 << rang)
        });
        Self {
            eleve: candidat.eleve,
            archivee: false,
            mots,
            lettres,
            genre: candidat.genre,
            naissance: candidat.naissance,
            tuteurs: candidat.tuteurs,
            telephones: candidat.telephones,
        }
    }
}

/// Lettres à ajouter, retirer ou remplacer pour passer d'un mot à l'autre.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut ligne: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonale = i;
        ligne[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let remplacee = diagonale + usize::from(x != y);
            diagonale = ligne[j + 1];
            ligne[j + 1] = remplacee.min(diagonale + 1).min(ligne[j] + 1);
        }
    }
    ligne[b.len()]
}

/// Un mot court ne supporte pas deux fautes : « Marc » et « Marie » sont deux
/// prénoms.
fn corrections_admises(longueur: usize) -> usize {
    match longueur {
        0..=3 => 0,
        4..=5 => 1,
        _ => CORRECTIONS_MAX,
    }
}

/// Lettres à corriger et mots omis pour passer d'un nom à l'autre. Chaque mot du
/// nom le plus court doit retrouver le sien dans l'autre, dans n'importe quel
/// ordre.
fn ecart_des_noms(a: &Fiche, b: &Fiche) -> Option<(usize, usize)> {
    let (court, long) = if a.mots.len() <= b.mots.len() {
        (a, b)
    } else {
        (b, a)
    };
    // Chaque lettre du nom court absente de l'autre est au moins une correction.
    let absentes = (court.lettres & !long.lettres).count_ones();
    if court.mots.len() < 2 || absentes > CORRECTIONS_MAX as u32 {
        return None;
    }
    let mut pris = vec![false; long.mots.len()];
    let mut corrections = 0;
    for mot in &court.mots {
        let (rang, cout) = long
            .mots
            .iter()
            .enumerate()
            .filter(|(rang, autre)| {
                !pris[*rang] && mot.len().abs_diff(autre.len()) <= CORRECTIONS_MAX
            })
            .map(|(rang, autre)| (rang, distance(mot, autre)))
            .min_by_key(|(_, cout)| *cout)?;
        if cout > corrections_admises(mot.len().max(long.mots[rang].len())) {
            return None;
        }
        pris[rang] = true;
        corrections += cout;
    }
    (corrections <= CORRECTIONS_MAX).then_some((corrections, long.mots.len() - court.mots.len()))
}

/// Une faute de saisie sur une date : un seul de ses nombres diffère, le jour et
/// le mois sont inversés, ou quelques jours séparent les deux.
fn dates_voisines(a: NaiveDate, b: NaiveDate) -> bool {
    let communs = [
        a.year() == b.year(),
        a.month() == b.month(),
        a.day() == b.day(),
    ]
    .iter()
    .filter(|egal| **egal)
    .count();
    communs >= 2
        || (a - b).num_days().abs() <= JOURS_VOISINS
        || (a.year() == b.year() && a.month() == b.day() && a.day() == b.month())
}

fn commun(a: &[String], b: &[String]) -> bool {
    a.iter().any(|valeur| b.contains(valeur))
}

pub fn comparer(a: &Fiche, b: &Fiche) -> Option<(Vec<&'static str>, Rang)> {
    // La date écarte presque toutes les paires, sans lire une lettre des noms : deux
    // mille élèves en font deux millions.
    let eloignes = matches!((a.naissance, b.naissance),
        (Some(x), Some(y)) if x != y && !dates_voisines(x, y));
    let tuteur = commun(&a.tuteurs, &b.tuteurs);
    let telephone = commun(&a.telephones, &b.telephones);
    if eloignes && !tuteur && !telephone {
        return None;
    }
    let (corrections, omis) = ecart_des_noms(a, b)?;
    let exact = corrections == 0;
    // « Exaucé » et « Exaucée » sont des jumeaux, pas une faute de frappe.
    if !exact && a.genre.is_some() && b.genre.is_some() && a.genre != b.genre {
        return None;
    }
    let date = match (a.naissance, b.naissance) {
        _ if eloignes => None,
        (Some(x), Some(y)) if x == y => Some((0, "Même date de naissance")),
        (Some(_), Some(_)) => Some((1, "Dates de naissance voisines")),
        // Une date manquante ne départage pas deux personnes du même nom.
        _ if exact => Some((2, "Date de naissance manquante")),
        _ => None,
    };
    // Sans date voisine, un tuteur commun désigne plutôt des frères et sœurs aux
    // prénoms ressemblants : le nom doit alors être le même.
    if date.is_none() && !(exact && (tuteur || telephone)) {
        return None;
    }
    let mut motifs = vec![match (exact, omis) {
        (true, 0) => "Même nom",
        (true, _) => "Même nom, moins complet",
        _ => "Nom presque identique",
    }];
    motifs.extend(date.map(|(_, motif)| motif));
    motifs.extend(tuteur.then_some("Même tuteur"));
    motifs.extend(telephone.then_some("Même téléphone"));
    let rang_date = date.map_or(3, |(rang, _)| rang);
    Some((motifs, (corrections, omis, rang_date)))
}

fn paire(a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    (a.min(b), a.max(b))
}

/// Ce que deux fiches semblables ont forcément en commun. Ne se comparent que
/// celles qui partagent un repère : deux mille élèves font deux millions de
/// paires, dont presque aucune ne mérite d'être lue.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Repere {
    AnMois(i32, u32),
    AnJour(i32, u32),
    MoisJour(u32, u32),
    /// Jour et mois dans l'ordre croissant : la même clé une fois inversés.
    JourOuMois(i32, u32, u32),
    /// Tranche de jours : chaque date occupe la sienne et la suivante.
    Tranche(i64),
    /// Tuteur ou téléphone.
    Proche(String),
    /// Une date manquante ne départage personne : à comparer à toutes.
    SansDate,
}

fn reperes(fiche: &Fiche) -> Vec<Repere> {
    let mut reperes: Vec<Repere> = fiche
        .tuteurs
        .iter()
        .chain(&fiche.telephones)
        .cloned()
        .map(Repere::Proche)
        .collect();
    let Some(date) = fiche.naissance else {
        reperes.push(Repere::SansDate);
        return reperes;
    };
    let (an, mois, jour) = (date.year(), date.month(), date.day());
    let tranche = i64::from(date.num_days_from_ce()).div_euclid(JOURS_VOISINS + 1);
    reperes.extend([
        Repere::AnMois(an, mois),
        Repere::AnJour(an, jour),
        Repere::MoisJour(mois, jour),
        Repere::JourOuMois(an, mois.min(jour), mois.max(jour)),
        Repere::Tranche(tranche),
        Repere::Tranche(tranche + 1),
    ]);
    reperes
}

/// Les élèves de l'école, prêts à être comparés. Lus une seule fois : un import
/// de deux mille lignes ne relit pas l'école à chaque ligne.
pub struct Annuaire {
    pub fiches: Vec<Fiche>,
    /// Rangs des fiches qui portent chaque repère.
    index: HashMap<Repere, Vec<usize>>,
    ecartees: HashMap<(Uuid, Uuid), (DateTime<Utc>, Uuid)>,
}

type LigneAnnuaire = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<NaiveDate>,
    Option<String>,
    Vec<String>,
    Vec<String>,
);

impl Annuaire {
    async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        let lignes: Vec<LigneAnnuaire> = sqlx::query_as(
            "SELECT s.id, s.status, p.search_name, p.gender, p.birth_date, p.phone,
                    coalesce(t.tuteurs, '{}'), coalesce(t.telephones, '{}')
             FROM students s
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             LEFT JOIN (
                 SELECT gs.student_id,
                        array_agg(g.id::text) || array_agg(q.search_name) AS tuteurs,
                        array_agg(q.phone) FILTER (WHERE q.phone IS NOT NULL) AS telephones
                 FROM guardian_students gs
                 JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
                 JOIN persons q ON q.tenant_id = g.tenant_id AND q.id = g.person_id
                 WHERE gs.tenant_id = $1 AND gs.status = 'active'
                 GROUP BY gs.student_id) t ON t.student_id = s.id
             WHERE s.tenant_id = $1
             ORDER BY p.search_name, s.created_at, s.id",
        )
        .bind(tenant)
        .fetch_all(&mut **op)
        .await?;
        let ecartees: Vec<(Uuid, Uuid, DateTime<Utc>, Uuid)> = sqlx::query_as(
            "SELECT student_a, student_b, dismissed_at, dismissed_by
             FROM student_duplicate_dismissals WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_all(&mut **op)
        .await?;
        Ok(Self::nouveau(
            lignes
                .into_iter()
                .map(
                    |(id, statut, nom, genre, naissance, telephone, tuteurs, mut telephones)| {
                        telephones.extend(telephone);
                        let mut fiche = Fiche::from(Candidat {
                            eleve: Some(id),
                            nom,
                            genre,
                            naissance,
                            tuteurs,
                            telephones,
                        });
                        fiche.archivee = statut == "archived";
                        fiche
                    },
                )
                .collect(),
            ecartees
                .into_iter()
                .map(|(a, b, le, par)| ((a, b), (le, par)))
                .collect(),
        ))
    }

    pub fn nouveau(
        fiches: Vec<Fiche>,
        ecartees: HashMap<(Uuid, Uuid), (DateTime<Utc>, Uuid)>,
    ) -> Self {
        let mut index: HashMap<Repere, Vec<usize>> = HashMap::new();
        for (rang, fiche) in fiches.iter().enumerate() {
            for repere in reperes(fiche) {
                index.entry(repere).or_default().push(rang);
            }
        }
        Self {
            fiches,
            index,
            ecartees,
        }
    }

    /// Rangs des fiches qui pourraient ressembler à celle-ci, dans l'ordre de l'école.
    pub fn voisines(&self, fiche: &Fiche) -> Vec<usize> {
        if fiche.naissance.is_none() {
            return (0..self.fiches.len()).collect();
        }
        let mut rangs: Vec<usize> = reperes(fiche)
            .iter()
            .chain([&Repere::SansDate])
            .filter_map(|repere| self.index.get(repere))
            .flatten()
            .copied()
            .collect();
        rangs.sort_unstable();
        rangs.dedup();
        rangs
    }

    /// Fiches ressemblantes, la plus proche d'abord. Une fiche archivée en est :
    /// l'élève revient peut-être, il suffit de la restaurer.
    fn probables(&self, candidat: Candidat) -> Vec<Ressemblance> {
        let mut candidat = Fiche::from(candidat);
        // Une fiche modifiée garde les tuteurs que l'école lui connaît.
        if let Some(connue) = self
            .fiches
            .iter()
            .find(|fiche| candidat.eleve.is_some() && fiche.eleve == candidat.eleve)
        {
            candidat.tuteurs.extend_from_slice(&connue.tuteurs);
            candidat.telephones.extend_from_slice(&connue.telephones);
        }
        let mut trouvees: Vec<Ressemblance> = self
            .voisines(&candidat)
            .into_iter()
            .map(|rang| &self.fiches[rang])
            .filter(|fiche| fiche.eleve != candidat.eleve)
            .filter_map(|fiche| {
                let eleve = fiche.eleve?;
                if candidat
                    .eleve
                    .is_some_and(|id| self.ecartees.contains_key(&paire(id, eleve)))
                {
                    return None;
                }
                let (motifs, rang) = comparer(&candidat, fiche)?;
                Some(Ressemblance {
                    eleve,
                    motifs,
                    rang,
                })
            })
            .collect();
        trouvees.sort_by_key(|trouvee| trouvee.rang);
        trouvees
    }

    /// Toutes les paires de l'école, la plus ressemblante d'abord. Archiver l'une
    /// des deux fiches règle la question.
    fn paires(&self) -> Vec<(Uuid, Ressemblance)> {
        let mut trouvees = Vec::new();
        for (place, premiere) in self.fiches.iter().enumerate() {
            if premiere.archivee {
                continue;
            }
            // Chaque paire se présente dans les deux sens : un seul est gardé.
            let suivantes = self.voisines(premiere).into_iter().filter(|r| *r > place);
            for seconde in suivantes.map(|rang| &self.fiches[rang]) {
                if seconde.archivee {
                    continue;
                }
                if let (Some(a), Some(eleve), Some((motifs, rang))) =
                    (premiere.eleve, seconde.eleve, comparer(premiere, seconde))
                {
                    trouvees.push((
                        a,
                        Ressemblance {
                            eleve,
                            motifs,
                            rang,
                        },
                    ));
                }
            }
        }
        trouvees.sort_by_key(|(_, seconde)| seconde.rang);
        trouvees
    }
}

/// Doublons probables de chaque candidat, dans l'ordre reçu. L'école n'est lue
/// qu'une fois, quel que soit leur nombre.
pub async fn probables(
    op: &mut Operation<'_>,
    candidats: Vec<Candidat>,
) -> Result<Vec<Vec<Ressemblance>>, ErreurApi> {
    let annuaire = Annuaire::charger(op).await?;
    Ok(candidats
        .into_iter()
        .map(|candidat| annuaire.probables(candidat))
        .collect())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filtres {
    /// `true` : les paires déjà écartées, pour pouvoir y revenir.
    dismissed: Option<String>,
}

/// Paires d'élèves qui sont peut-être la même personne (UX-STD-07).
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    let perimetre = op.perimetre("student.update").await?;
    let mut controle = Controle::default();
    let ecartees = controle
        .choix(
            "dismissed",
            filtres.dismissed.as_deref(),
            &["true", "false"],
        )
        .is_some_and(|valeur| valeur == "true");
    controle.terminer()?;

    let annuaire = Annuaire::charger(&mut op).await?;
    let mut paires = annuaire.paires();
    paires.retain(|(a, seconde)| {
        annuaire.ecartees.contains_key(&paire(*a, seconde.eleve)) == ecartees
    });
    if !perimetre.complet {
        let ids: Vec<Uuid> = paires
            .iter()
            .flat_map(|(a, seconde)| [*a, seconde.eleve])
            .collect();
        let couverts: HashSet<Uuid> = eleves_couverts(&mut op, &perimetre, &ids).await?;
        paires.retain(|(a, seconde)| couverts.contains(a) && couverts.contains(&seconde.eleve));
    }
    let total = i64::try_from(paires.len()).unwrap_or(i64::MAX);
    let debut = usize::try_from(pagination.decalage()).unwrap_or(usize::MAX);
    let montrees: Vec<(Uuid, Ressemblance)> = paires
        .into_iter()
        .skip(debut)
        .take(usize::try_from(pagination.limite()).unwrap_or_default())
        .collect();
    let ids: Vec<Uuid> = montrees
        .iter()
        .flat_map(|(a, seconde)| [*a, seconde.eleve])
        .collect();
    let lignes = lignes_des_eleves(&mut op, &ids).await?;
    let auteurs = auteurs(&mut op, &annuaire, &montrees).await?;
    op.valider().await?;
    let items: Vec<Value> = montrees
        .iter()
        .map(|(a, seconde)| {
            let ecartee = annuaire.ecartees.get(&paire(*a, seconde.eleve));
            json!({
                "students": [lignes.get(a), lignes.get(&seconde.eleve)],
                "reasons": seconde.motifs,
                "dismissed_at": ecartee.map(|(le, _)| le),
                "dismissed_by": ecartee.and_then(|(_, par)| auteurs.get(par)),
            })
        })
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

async fn auteurs(
    op: &mut Operation<'_>,
    annuaire: &Annuaire,
    paires: &[(Uuid, Ressemblance)],
) -> Result<HashMap<Uuid, String>, ErreurApi> {
    let comptes: HashSet<Uuid> = paires
        .iter()
        .filter_map(|(a, seconde)| annuaire.ecartees.get(&paire(*a, seconde.eleve)))
        .map(|(_, par)| *par)
        .collect();
    if comptes.is_empty() {
        return Ok(HashMap::new());
    }
    let libelles: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
            .bind(comptes.into_iter().collect::<Vec<_>>())
            .fetch_all(&mut **op)
            .await?;
    Ok(libelles.into_iter().collect())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Paire {
    /// Les deux fiches comparées, dans n'importe quel ordre.
    student_ids: Vec<Uuid>,
}

impl Paire {
    /// Les deux élèves existent et sont dans le périmètre de l'acteur.
    async fn controler(&self, op: &mut Operation<'_>) -> Result<(Uuid, Uuid), ErreurApi> {
        let [a, b] = self.student_ids[..] else {
            return Err(ErreurApi::validation(vec![
                "student_ids : Indiquez les deux fiches comparées.".to_string(),
            ]));
        };
        if a == b {
            return Err(ErreurApi::validation(vec![
                "student_ids : Ces deux fiches sont la même.".to_string(),
            ]));
        }
        let perimetre = op.perimetre("student.update").await?;
        if eleves_couverts(op, &perimetre, &[a, b]).await?.len() < 2 {
            return Err(ErreurApi::introuvable("Élève introuvable."));
        }
        Ok(paire(a, b))
    }
}

/// Ce sont deux personnes : la paire n'est plus signalée. Les fiches ne changent
/// pas.
pub async fn ecarter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Paire>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    let (a, b) = saisie.controler(&mut op).await?;
    let nouvelle = sqlx::query(
        "INSERT INTO student_duplicate_dismissals
             (id, tenant_id, student_a, student_b, dismissed_by)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (tenant_id, student_a, student_b) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(a)
    .bind(b)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?
    .rows_affected()
        > 0;
    if nouvelle {
        op.auditer(
            "student.duplicate_dismissed",
            "student",
            Some(a),
            None,
            Some(&json!({ "student_ids": [a, b] })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "student_ids": [a, b], "dismissed": true })).into_response())
}

/// Remet une paire écartée dans la liste à vérifier.
pub async fn reprendre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Paire>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    let (a, b) = saisie.controler(&mut op).await?;
    let retiree = sqlx::query(
        "DELETE FROM student_duplicate_dismissals
         WHERE tenant_id = $1 AND student_a = $2 AND student_b = $3",
    )
    .bind(acteur.tenant_id())
    .bind(a)
    .bind(b)
    .execute(&mut *op)
    .await?
    .rows_affected()
        > 0;
    if retiree {
        op.auditer(
            "student.duplicate_restored",
            "student",
            Some(a),
            Some(&json!({ "student_ids": [a, b] })),
            None,
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "student_ids": [a, b], "dismissed": false })).into_response())
}

#[cfg(test)]
mod tests {
    use kernel::texte::normaliser;

    use super::*;

    fn fiche(nom: &str, naissance: &str) -> Candidat {
        Candidat {
            nom: normaliser(nom),
            naissance: NaiveDate::parse_from_str(naissance, "%Y-%m-%d").ok(),
            ..Candidat::default()
        }
    }

    fn motifs(a: Candidat, b: Candidat) -> Option<Vec<&'static str>> {
        comparer(&a.into(), &b.into()).map(|(motifs, _)| motifs)
    }

    #[test]
    fn l_ordre_les_accents_un_post_nom_omis_et_deux_lettres_ne_cachent_pas_un_doublon() {
        for (a, b, motif) in [
            ("Kabeya Élodie", "elodie KABEYA", "Même nom"),
            (
                "Kabeya wa Ilunga Élodie",
                "Kabeya Élodie",
                "Même nom, moins complet",
            ),
            (
                "Kabeya Ilunga Élodie",
                "Kabea Ilunga Elodie",
                "Nom presque identique",
            ),
            (
                "Tshibangu Merveille",
                "Tshibngu Merveile",
                "Nom presque identique",
            ),
        ] {
            assert_eq!(
                motifs(fiche(a, "2012-03-14"), fiche(b, "2012-03-14")),
                Some(vec![motif, "Même date de naissance"]),
                "{a} / {b}"
            );
        }
    }

    #[test]
    fn deux_personnes_differentes_ne_sont_pas_signalees() {
        for (a, b) in [
            // Trois lettres d'écart, un autre prénom, ou un seul mot en commun.
            ("Kabeya Élodie", "Kasongo Élodie"),
            ("Kabila Marc", "Kabila Marie"),
            ("Kabila Ilunga Aline", "Kabila Ilunga David"),
            ("Kabeya", "Kabeya Élodie"),
        ] {
            assert_eq!(
                motifs(fiche(a, "2012-03-14"), fiche(b, "2012-03-14")),
                None,
                "{a} / {b}"
            );
        }
        // Homonymes, nés à des années d'écart.
        assert_eq!(
            motifs(
                fiche("Kabeya Élodie", "2012-03-14"),
                fiche("Kabeya Élodie", "2010-01-01")
            ),
            None
        );
    }

    #[test]
    fn une_date_mal_saisie_reste_voisine() {
        let date = |texte: &str| NaiveDate::parse_from_str(texte, "%Y-%m-%d").expect("date");
        for (a, b) in [
            ("2012-03-14", "2012-03-15"),
            ("2012-03-31", "2012-04-01"),
            ("2012-03-14", "2013-03-14"),
            ("2012-03-14", "2012-08-14"),
            ("2012-03-04", "2012-04-03"),
        ] {
            assert!(dates_voisines(date(a), date(b)), "{a} / {b}");
        }
        assert!(!dates_voisines(date("2012-03-14"), date("2012-05-20")));
        assert_eq!(
            motifs(
                fiche("Kabeya Élodie", "2012-03-14"),
                fiche("Kabeya Élodie", "2012-03-15")
            ),
            Some(vec!["Même nom", "Dates de naissance voisines"])
        );
        assert_eq!(
            motifs(
                fiche("Kabeya Élodie", "2012-03-14"),
                fiche("Kabeya Élodie", "")
            ),
            Some(vec!["Même nom", "Date de naissance manquante"])
        );
    }

    #[test]
    fn un_tuteur_commun_rapproche_un_meme_nom_mais_pas_des_freres_et_soeurs() {
        let avec = |nom: &str, date: &str| Candidat {
            tuteurs: vec!["kabeya marthe".into()],
            telephones: vec!["+243812345678".into()],
            ..fiche(nom, date)
        };
        assert_eq!(
            motifs(
                avec("Kabeya Élodie", "2012-03-14"),
                avec("Kabeya Ilunga Élodie", "2008-01-01")
            ),
            Some(vec![
                "Même nom, moins complet",
                "Même tuteur",
                "Même téléphone"
            ])
        );
        // Aline et Alice, sœurs ; jumeaux aux prénoms différents ou de sexes différents.
        assert_eq!(
            motifs(
                avec("Kabeya Aline", "2012-03-14"),
                avec("Kabeya Alice", "2008-01-01")
            ),
            None
        );
        assert_eq!(
            motifs(
                avec("Kabeya Mbuyi", "2012-03-14"),
                avec("Kabeya Kabanga", "2012-03-14")
            ),
            None
        );
        let sexe = |nom: &str, genre: &str| Candidat {
            genre: Some(genre.into()),
            ..avec(nom, "2012-03-14")
        };
        assert_eq!(
            motifs(sexe("Kabeya Exauce", "M"), sexe("Kabeya Exaucee", "F")),
            None
        );
        assert!(motifs(sexe("Kabeya Exauce", "M"), sexe("Kabeya Exaucee", "M")).is_some());
    }

    /// Le raccourci par repères trouve exactement ce que trouverait la comparaison de
    /// toutes les paires.
    #[test]
    fn les_reperes_ne_perdent_aucune_paire() {
        // Suite reproductible : noms, dates et tuteurs qui se croisent souvent.
        let mut graine = 7_u32;
        let mut tirer = |borne: u32| {
            graine = graine.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (graine >> 16) % borne
        };
        let noms = [
            "kabeya", "kabea", "ilunga", "mbuyi", "mbuy", "aline", "alice", "ruth",
        ];
        let debut = NaiveDate::from_ymd_opt(2010, 1, 1).expect("date");
        let fiches: Vec<Fiche> = (1..=500_u128)
            .map(|rang| {
                let mut nom = || noms[tirer(8) as usize];
                let nom = format!("{} {}", nom(), nom());
                let date = debut + chrono::Days::new(u64::from(tirer(900)));
                Candidat {
                    eleve: Some(Uuid::from_u128(rang)),
                    nom,
                    naissance: (tirer(25) != 0).then_some(date),
                    tuteurs: vec![format!("tuteur {}", tirer(80))],
                    telephones: vec![format!("+2438100000{:02}", tirer(90))],
                    ..Candidat::default()
                }
                .into()
            })
            .collect();
        let mut attendues = Vec::new();
        for (rang, a) in fiches.iter().enumerate() {
            for b in &fiches[rang + 1..] {
                if comparer(a, b).is_some() {
                    attendues.push((a.eleve.expect("fiche"), b.eleve.expect("fiche")));
                }
            }
        }
        assert!(attendues.len() > 200, "{} paires", attendues.len());
        let mut trouvees: Vec<(Uuid, Uuid)> = Annuaire::nouveau(fiches, HashMap::new())
            .paires()
            .into_iter()
            .map(|(a, seconde)| (a, seconde.eleve))
            .collect();
        trouvees.sort_unstable();
        assert_eq!(trouvees, attendues);
    }

    #[test]
    fn la_distance_compte_les_lettres_a_corriger() {
        let d = |a: &str, b: &str| {
            distance(
                &a.chars().collect::<Vec<_>>(),
                &b.chars().collect::<Vec<_>>(),
            )
        };
        for (a, b, attendue) in [
            ("kabeya", "kabeya", 0),
            ("kabeya", "kabea", 1),
            ("kabeya", "kabyea", 2),
            ("", "abc", 3),
            ("abc", "", 3),
        ] {
            assert_eq!(d(a, b), attendue, "{a} / {b}");
        }
    }
}
