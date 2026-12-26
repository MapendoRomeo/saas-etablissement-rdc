//! Écriture des notes d'une évaluation non publiée (US-11-03), commune à la
//! grille de saisie et à la synchronisation hors ligne.
//!
//! La concurrence se règle ligne à ligne : une ligne dont la version a changé
//! n'écrase rien et rend la valeur du serveur ; les autres sont écrites.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use socle::Operation;
use uuid::Uuid;

use crate::acces::EvaluationCiblee;
use crate::erreurs::{Echec, NOTE_HORS_BORNES};

pub const COMMENTAIRE_MAX: usize = 500;
/// Précision de `marks.score`.
const DECIMALES_NOTE: u32 = 2;

/// Distingue un champ absent (`None`) d'un champ nul (`Some(None)`).
pub fn champ_present<'de, D>(lecteur: D) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(lecteur).map(Some)
}

/// Note demandée pour un élève.
#[derive(Debug, Clone, Deserialize)]
pub struct LigneSaisie {
    pub enrollment_id: Uuid,
    pub score: Option<Decimal>,
    #[serde(default)]
    pub is_absent: bool,
    /// Absent : commentaire inchangé ; nul ou vide : effacé.
    #[serde(default, deserialize_with = "champ_present")]
    pub comment: Option<Option<String>>,
    /// Version lue par le client ; absente si l'élève n'avait pas de note.
    pub version: Option<i64>,
}

impl LigneSaisie {
    fn commentaire(&self, actuel: Option<&str>) -> Option<String> {
        match &self.comment {
            None => actuel.map(str::to_string),
            Some(nouveau) => nouveau
                .as_deref()
                .map(str::trim)
                .filter(|texte| !texte.is_empty())
                .map(str::to_string),
        }
    }
}

/// Note enregistrée, telle que le serveur la connaît.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct NoteServeur {
    pub mark_id: Uuid,
    pub evaluation_id: Uuid,
    pub enrollment_id: Uuid,
    pub score: Option<Decimal>,
    pub is_absent: bool,
    pub comment: Option<String>,
    pub status: String,
    pub version: i64,
    pub entered_by: Uuid,
    pub updated_at: DateTime<Utc>,
}

impl NoteServeur {
    fn egale(&self, score: Option<Decimal>, absent: bool, commentaire: Option<&str>) -> bool {
        self.score == score
            && self.is_absent == absent
            && self.comment.as_deref().unwrap_or_default() == commentaire.unwrap_or_default()
    }

    /// Ligne sans valeur (note effacée) : la remplir n'écrase rien.
    fn vide(&self) -> bool {
        self.egale(None, false, None)
    }

    fn valeur(&self) -> Value {
        valeur_auditee(
            self.enrollment_id,
            self.score,
            self.is_absent,
            self.comment.as_deref(),
        )
    }
}

fn valeur_auditee(
    inscription: Uuid,
    score: Option<Decimal>,
    absent: bool,
    commentaire: Option<&str>,
) -> Value {
    json!({
        "enrollment_id": inscription, "score": score, "is_absent": absent, "comment": commentaire,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Issue {
    Applied,
    /// Valeur déjà enregistrée à l'identique.
    Unchanged,
    /// Une autre valeur a été enregistrée entre-temps ; rien n'est écrit.
    Conflict,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneTraitee {
    pub enrollment_id: Uuid,
    pub status: Issue,
    /// Valeur du serveur après traitement ; nulle si l'élève n'a pas de note.
    pub mark: Option<NoteServeur>,
}

/// Origine d'une saisie faite hors ligne.
#[derive(Debug, Clone, Copy)]
pub struct Origine {
    pub client_mutation_id: Uuid,
    pub recorded_at: DateTime<Utc>,
}

/// Erreurs d'une note : bornes, décimales, absence avec une valeur.
pub fn verifier_note(
    champ: &str,
    score: Option<Decimal>,
    absent: bool,
    maximum: Decimal,
) -> Result<(), String> {
    match score {
        Some(_) if absent => Err(format!(
            "{champ} : un élève absent n'a pas de note. Laissez la note vide."
        )),
        Some(note) if note < Decimal::ZERO || note > maximum => Err(format!(
            "{champ} : la note doit être comprise entre 0 et {}.",
            afficher(maximum)
        )),
        Some(note) if note.normalize().scale() > DECIMALES_NOTE => {
            Err(format!("{champ} : deux décimales au plus."))
        }
        _ => Ok(()),
    }
}

/// « 20.00 » → « 20 », « 12.50 » → « 12,5 ».
pub fn afficher(valeur: Decimal) -> String {
    valeur.normalize().to_string().replace('.', ",")
}

fn verifier_lignes(evaluation: &EvaluationCiblee, lignes: &[LigneSaisie]) -> Result<(), Echec> {
    let (mut bornes, mut autres) = (Vec::new(), Vec::new());
    let mut vus = BTreeSet::new();
    for (rang, ligne) in lignes.iter().enumerate() {
        if !vus.insert(ligne.enrollment_id) {
            autres.push(format!(
                "marks[{rang}].enrollment_id : cet élève figure deux fois dans la saisie."
            ));
        }
        if let Err(erreur) = verifier_note(
            &format!("marks[{rang}].score"),
            ligne.score,
            ligne.is_absent,
            evaluation.max_score,
        ) {
            bornes.push(erreur);
        }
        if let Some(Some(commentaire)) = &ligne.comment
            && commentaire.trim().chars().count() > COMMENTAIRE_MAX
        {
            autres.push(format!(
                "marks[{rang}].comment : {COMMENTAIRE_MAX} caractères au plus."
            ));
        }
    }
    if !autres.is_empty() {
        autres.extend(bornes);
        return Err(Echec::Saisie(autres));
    }
    if bornes.is_empty() {
        return Ok(());
    }
    Err(Echec::Regle(
        NOTE_HORS_BORNES,
        format!(
            "Une note n'est pas valide : elle doit être comprise entre 0 et {}, avec deux décimales au plus.",
            afficher(evaluation.max_score)
        )
        .into(),
        bornes,
    ))
}

/// Notes enregistrées de ces élèves, réservées jusqu'à la fin de la transaction.
async fn notes_reservees(
    op: &mut Operation<'_>,
    evaluation: Uuid,
    inscriptions: &[Uuid],
) -> Result<HashMap<Uuid, NoteServeur>, Echec> {
    let notes: Vec<NoteServeur> = sqlx::query_as(
        "SELECT id AS mark_id, evaluation_id, enrollment_id, score, is_absent, comment, status,
                version, entered_by, updated_at
         FROM marks
         WHERE tenant_id = $1 AND evaluation_id = $2 AND enrollment_id = ANY($3)
         ORDER BY enrollment_id
         FOR UPDATE",
    )
    .bind(op.acteur.tenant_id())
    .bind(evaluation)
    .bind(inscriptions)
    .fetch_all(&mut **op)
    .await?;
    Ok(notes
        .into_iter()
        .map(|note| (note.enrollment_id, note))
        .collect())
}

/// Colonnes d'un lot, dans le même ordre, pour `unnest`.
#[derive(Default)]
struct Lot {
    inscriptions: Vec<Uuid>,
    scores: Vec<Option<Decimal>>,
    absences: Vec<bool>,
    commentaires: Vec<Option<String>>,
}

impl Lot {
    fn ajouter(&mut self, ligne: &LigneSaisie, commentaire: Option<String>) {
        self.inscriptions.push(ligne.enrollment_id);
        self.scores.push(ligne.score);
        self.absences.push(ligne.is_absent);
        self.commentaires.push(commentaire);
    }

    fn est_vide(&self) -> bool {
        self.inscriptions.is_empty()
    }
}

/// Écrit un lot de notes. L'appelant a vérifié l'accès au cours et chargé
/// l'évaluation avec [`crate::acces::Usage::SaisieDeNotes`] ; créer et modifier
/// exigent chacun leur permission.
pub async fn ecrire_notes(
    op: &mut Operation<'_>,
    evaluation: &EvaluationCiblee,
    lignes: &[LigneSaisie],
    origine: Option<Origine>,
) -> Result<Vec<LigneTraitee>, Echec> {
    evaluation.exiger_modifiable()?;
    verifier_lignes(evaluation, lignes)?;
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let inscriptions: Vec<Uuid> = lignes.iter().map(|ligne| ligne.enrollment_id).collect();
    let presents: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM enrollments
         WHERE tenant_id = $1 AND class_id = $2 AND status = 'active' AND id = ANY($3)",
    )
    .bind(tenant)
    .bind(evaluation.class_id)
    .bind(&inscriptions)
    .fetch_one(&mut **op)
    .await?;
    if usize::try_from(presents).ok() != Some(inscriptions.len()) {
        return Err(Echec::introuvable(
            "Un élève de cette saisie n'est pas inscrit dans la classe.",
        ));
    }

    let existantes = notes_reservees(op, evaluation.id, &inscriptions).await?;
    let (mut nouvelles, mut modifiees) = (Lot::default(), Lot::default());
    let mut issues: BTreeMap<Uuid, Issue> = BTreeMap::new();
    let mut avant = Vec::new();
    for ligne in lignes {
        let issue = match existantes.get(&ligne.enrollment_id) {
            None => {
                let commentaire = ligne.commentaire(None);
                if ligne.score.is_none() && !ligne.is_absent && commentaire.is_none() {
                    Issue::Unchanged
                } else {
                    nouvelles.ajouter(ligne, commentaire);
                    Issue::Applied
                }
            }
            Some(note) => {
                let commentaire = ligne.commentaire(note.comment.as_deref());
                if note.egale(ligne.score, ligne.is_absent, commentaire.as_deref()) {
                    Issue::Unchanged
                } else if ligne.version == Some(note.version)
                    || (ligne.version.is_none() && note.vide())
                {
                    avant.push(note.valeur());
                    modifiees.ajouter(ligne, commentaire);
                    Issue::Applied
                } else {
                    Issue::Conflict
                }
            }
        };
        issues.insert(ligne.enrollment_id, issue);
    }
    for (lot, permission) in [(&nouvelles, "grade.create"), (&modifiees, "grade.update")] {
        if !lot.est_vide() {
            evaluation.exiger_ecriture(op, permission).await?;
        }
    }

    let mutation = origine.map(|origine| origine.client_mutation_id);
    if !nouvelles.est_vide() {
        let creees: Vec<Uuid> = sqlx::query_scalar(
            "INSERT INTO marks
                 (id, tenant_id, evaluation_id, enrollment_id, score, is_absent, comment,
                  entered_by, client_mutation_id, synced_at)
             SELECT gen_random_uuid(), $1, $2, x.inscription, x.score, x.absent, x.commentaire,
                    $7, $8, CASE WHEN $8::uuid IS NOT NULL THEN now() END
             FROM unnest($3::uuid[], $4::numeric[], $5::boolean[], $6::text[])
                  AS x(inscription, score, absent, commentaire)
             ON CONFLICT (tenant_id, evaluation_id, enrollment_id) DO NOTHING
             RETURNING enrollment_id",
        )
        .bind(tenant)
        .bind(evaluation.id)
        .bind(&nouvelles.inscriptions)
        .bind(&nouvelles.scores)
        .bind(&nouvelles.absences)
        .bind(&nouvelles.commentaires)
        .bind(auteur)
        .bind(mutation)
        .fetch_all(&mut **op)
        .await?;
        // Première saisie simultanée du même élève : l'autre a gagné.
        for inscription in &nouvelles.inscriptions {
            if !creees.contains(inscription) {
                issues.insert(*inscription, Issue::Conflict);
            }
        }
    }
    if !modifiees.est_vide() {
        // Lignes réservées plus haut : leur version n'a pas pu changer.
        sqlx::query(
            "UPDATE marks m
             SET score = x.score, is_absent = x.absent, comment = x.commentaire,
                 entered_by = $7, entered_at = now(), client_mutation_id = $8,
                 synced_at = CASE WHEN $8::uuid IS NOT NULL THEN now() END,
                 updated_at = now(), version = m.version + 1
             FROM unnest($3::uuid[], $4::numeric[], $5::boolean[], $6::text[])
                  AS x(inscription, score, absent, commentaire)
             WHERE m.tenant_id = $1 AND m.evaluation_id = $2 AND m.enrollment_id = x.inscription",
        )
        .bind(tenant)
        .bind(evaluation.id)
        .bind(&modifiees.inscriptions)
        .bind(&modifiees.scores)
        .bind(&modifiees.absences)
        .bind(&modifiees.commentaires)
        .bind(auteur)
        .bind(mutation)
        .execute(&mut **op)
        .await?;
    }

    let actuelles = notes_reservees(op, evaluation.id, &inscriptions).await?;
    let traitees: Vec<LigneTraitee> = lignes
        .iter()
        .map(|ligne| LigneTraitee {
            enrollment_id: ligne.enrollment_id,
            status: issues
                .get(&ligne.enrollment_id)
                .copied()
                .unwrap_or(Issue::Unchanged),
            mark: actuelles.get(&ligne.enrollment_id).cloned(),
        })
        .collect();
    let apres: Vec<Value> = traitees
        .iter()
        .filter(|ligne| ligne.status == Issue::Applied)
        .filter_map(|ligne| ligne.mark.as_ref().map(NoteServeur::valeur))
        .collect();
    if !apres.is_empty() {
        let mut details = json!({
            "evaluation": evaluation.title, "max_score": evaluation.max_score, "marks": apres,
        });
        if let Some(origine) = origine {
            details["client_mutation_id"] = json!(origine.client_mutation_id);
            details["recorded_at"] = json!(origine.recorded_at);
        }
        op.auditer(
            "mark.recorded",
            "evaluation",
            Some(evaluation.id),
            (!avant.is_empty())
                .then(|| json!({ "marks": avant }))
                .as_ref(),
            Some(&details),
        )
        .await?;
    }
    Ok(traitees)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(texte: &str) -> Decimal {
        texte.parse().expect("décimal")
    }

    #[test]
    fn une_note_est_bornee_et_limitee_a_deux_decimales() {
        for valide in ["0", "20", "20.00", "12.5", "0.25", "7.500"] {
            assert!(
                verifier_note("score", Some(d(valide)), false, d("20.00")).is_ok(),
                "{valide}"
            );
        }
        for invalide in ["-0.5", "20.01", "100", "12.345"] {
            assert!(
                verifier_note("score", Some(d(invalide)), false, d("20.00")).is_err(),
                "{invalide}"
            );
        }
        assert_eq!(
            verifier_note("score", Some(d("21")), false, d("20.00")).unwrap_err(),
            "score : la note doit être comprise entre 0 et 20."
        );
    }

    #[test]
    fn un_absent_n_a_pas_de_note_et_une_note_vide_est_admise() {
        assert!(verifier_note("score", Some(d("0")), true, d("20")).is_err());
        assert!(verifier_note("score", None, true, d("20")).is_ok());
        assert!(verifier_note("score", None, false, d("20")).is_ok());
    }

    #[test]
    fn un_commentaire_absent_est_conserve_et_un_commentaire_nul_est_efface() {
        let lire = |texte: &str| -> LigneSaisie { serde_json::from_str(texte).expect("ligne") };
        let base = r#""enrollment_id":"00000000-0000-0000-0000-000000000001","score":12.5"#;
        let absent = lire(&format!("{{{base}}}"));
        assert_eq!(absent.commentaire(Some("Revoir")), Some("Revoir".into()));
        assert_eq!(absent.score, Some(d("12.5")), "nombre accepté");
        for efface in ["null", "\"\"", "\"  \""] {
            let ligne = lire(&format!("{{{base},\"comment\":{efface}}}"));
            assert_eq!(ligne.commentaire(Some("Revoir")), None);
        }
        let nouveau = lire(&format!("{{{base},\"comment\":\" Bien \"}}"));
        assert_eq!(nouveau.commentaire(None), Some("Bien".into()));
        let chaine =
            lire(r#"{"enrollment_id":"00000000-0000-0000-0000-000000000001","score":"16.50"}"#);
        assert_eq!(chaine.score, Some(d("16.50")), "chaîne acceptée");
    }

    #[test]
    fn les_bornes_s_affichent_sans_zeros_inutiles() {
        assert_eq!(afficher(d("20.00")), "20");
        assert_eq!(afficher(d("12.50")), "12,5");
    }
}
