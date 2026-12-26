//! Génération des bulletins d'une classe (US-12-02).
//!
//! Rejouable : un bulletin déjà généré est recalculé sur place et garde son
//! numéro, sa conduite et son application ; un bulletin publié n'est jamais
//! touché. Le nombre de requêtes ne dépend pas de l'effectif.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{Datelike as _, SubsecRound as _, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::exiger_classe;
use crate::composition::composer;
use crate::controles::{controler, reference};
use crate::dossier::Dossier;
use crate::instantane::{Instantane, empreinte};
use crate::modele::{Echelon, Reglages};

#[derive(Debug, Deserialize)]
pub struct Demande {
    class_id: Uuid,
    /// Absente : synthèse annuelle.
    #[serde(default)]
    period_id: Option<Uuid>,
    /// Autorisation explicite de générer avant la clôture, pour relecture. Ne
    /// permet pas de publier.
    #[serde(default)]
    allow_open_period: bool,
}

/// Bulletin à écrire. `version` : celle lue, pour un remplacement.
pub struct Ecriture {
    pub id: Uuid,
    pub conduite: Option<String>,
    pub application: Option<String>,
    pub contenu: Instantane,
    pub version: i64,
}

impl Ecriture {
    /// Colonnes de `report_cards`, toutes tirées de l'instantané : la liste
    /// et le bulletin ne peuvent pas diverger.
    fn colonnes(&self) -> Value {
        let contenu = self.contenu.valeur();
        let bulletin = &self.contenu;
        json!({
            "id": self.id,
            "version": self.version,
            "number": bulletin.number,
            "enrollment_id": bulletin.student.enrollment_id,
            "revision": bulletin.revision,
            "supersedes_id": bulletin.amendment.as_ref().map(|avenant| avenant.supersedes_id),
            "amendment_reason": bulletin.amendment.as_ref().map(|avenant| &avenant.reason),
            "subject_count": bulletin.result.subject_count,
            "general_total": bulletin.result.points,
            "general_max": bulletin.result.max,
            "general_percentage": bulletin.result.percentage,
            "rank": bulletin.result.rank,
            "class_size": bulletin.class_size,
            "decision": bulletin.decision.as_ref().map(|decision| &decision.label),
            "conduct": self.conduite,
            "application": self.application,
            "checksum": empreinte(&contenu),
            "snapshot": contenu,
        })
    }
}

fn lot(ecritures: &[Ecriture]) -> Value {
    Value::Array(ecritures.iter().map(Ecriture::colonnes).collect())
}

/// Conduite ou application telle qu'imprimée : « B (Bonne) » si l'école a une
/// échelle, sinon le texte saisi.
pub fn imprimer(echelle: &[Echelon], valeur: Option<&str>) -> Option<String> {
    let valeur = valeur?;
    Some(
        echelle
            .iter()
            .find(|echelon| echelon.code == valeur)
            .map_or_else(
                || valeur.to_owned(),
                |e| format!("{} ({})", e.code, e.label),
            ),
    )
}

pub fn apprecier(
    contenu: &mut Instantane,
    reglages: &Reglages,
    conduite: Option<&str>,
    application: Option<&str>,
) {
    contenu.conduct = imprimer(&reglages.conduct_scale, conduite);
    contenu.application = imprimer(&reglages.application_scale, application);
}

/// Une seule écriture à la fois par classe et par période : deux générations
/// simultanées s'enchaînent au lieu de se heurter.
pub async fn verrouiller(
    op: &mut Operation<'_>,
    classe: Uuid,
    periode: Option<Uuid>,
) -> Result<(), ErreurApi> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 12))")
        .bind(format!(
            "bulletins:{classe}:{}",
            periode.unwrap_or_default()
        ))
        .execute(&mut **op)
        .await?;
    Ok(())
}

pub async fn nom_auteur(op: &mut Operation<'_>) -> Result<String, ErreurApi> {
    let auteur = op.acteur.user_id();
    let nom: Option<String> =
        sqlx::query_scalar("SELECT label FROM libelles_comptes(ARRAY[$1::uuid])")
            .bind(auteur)
            .fetch_optional(&mut **op)
            .await?;
    Ok(nom.unwrap_or_default())
}

pub async fn inserer(
    op: &mut Operation<'_>,
    dossier: &Dossier,
    modele: Uuid,
    ecritures: &[Ecriture],
) -> Result<(), ErreurApi> {
    if ecritures.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO report_cards
             (id, tenant_id, number, enrollment_id, academic_year_id, class_id, period_id,
              report_card_type, revision, supersedes_id, amendment_reason, template_id,
              template_version, status, subject_count, general_total, general_max,
              general_percentage, rank, class_size, decision, conduct, application, snapshot,
              checksum, generated_by)
         SELECT l.id, $1, l.number, l.enrollment_id, $2, $3, $4, $5, l.revision, l.supersedes_id,
                l.amendment_reason, $6, $7, 'generated', l.subject_count, l.general_total,
                l.general_max, l.general_percentage, l.rank, l.class_size, l.decision, l.conduct,
                l.application, l.snapshot, l.checksum, $8
         FROM jsonb_to_recordset($9) AS l(
                id uuid, number text, enrollment_id uuid, revision integer, supersedes_id uuid,
                amendment_reason text, subject_count integer, general_total numeric,
                general_max numeric, general_percentage numeric, rank integer, class_size integer,
                decision text, conduct text, application text, snapshot jsonb, checksum text)",
    )
    .bind(op.acteur.tenant_id())
    .bind(dossier.classe.academic_year_id)
    .bind(dossier.classe.id)
    .bind(dossier.periode.as_ref().map(|periode| periode.id))
    .bind(dossier.genre.code())
    .bind(modele)
    .bind(dossier.modele.version_format)
    .bind(op.acteur.user_id())
    .bind(lot(ecritures))
    .execute(&mut **op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "report_cards_en_cours_unique",
                "AMENDMENT_IN_PROGRESS",
                "Une version corrigée de ce bulletin est déjà en préparation.",
            )],
        )
    })?;
    Ok(())
}

/// Réécrit des bulletins non publiés. Un bulletin modifié entre-temps (conduite
/// saisie par un collègue) annule toute l'opération.
pub async fn remplacer(
    op: &mut Operation<'_>,
    dossier: &Dossier,
    modele: Uuid,
    ecritures: &[Ecriture],
) -> Result<(), ErreurApi> {
    if ecritures.is_empty() {
        return Ok(());
    }
    let ecrits = sqlx::query(
        "UPDATE report_cards r
         SET class_id = $2, template_id = $3, template_version = $4, status = 'generated',
             subject_count = l.subject_count, general_total = l.general_total,
             general_max = l.general_max, general_percentage = l.general_percentage,
             rank = l.rank, class_size = l.class_size, decision = l.decision,
             snapshot = l.snapshot, checksum = l.checksum, generated_by = $5,
             generated_at = now(), reviewed_by = NULL, reviewed_at = NULL, updated_at = now(),
             version = r.version + 1
         FROM jsonb_to_recordset($6) AS l(
                id uuid, version bigint, subject_count integer, general_total numeric,
                general_max numeric, general_percentage numeric, rank integer, class_size integer,
                decision text, snapshot jsonb, checksum text)
         WHERE r.tenant_id = $1 AND r.id = l.id AND r.version = l.version
           AND r.status IN ('draft', 'generated', 'reviewed')",
    )
    .bind(op.acteur.tenant_id())
    .bind(dossier.classe.id)
    .bind(modele)
    .bind(dossier.modele.version_format)
    .bind(op.acteur.user_id())
    .bind(lot(ecritures))
    .execute(&mut **op)
    .await?;
    if ecrits.rows_affected() == ecritures.len() as u64 {
        Ok(())
    } else {
        Err(ErreurApi::version_perimee())
    }
}

pub async fn generer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(demande): Corps<Demande>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.generate").await?;
    exiger_classe(&mut op, "reportcard.generate", demande.class_id).await?;
    verrouiller(&mut op, demande.class_id, demande.period_id).await?;
    let mut dossier = Dossier::charger(&mut op, demande.class_id, demande.period_id, &[]).await?;
    let bulletins = composer(&dossier);
    let bilan = controler(&dossier, &bulletins, 0);
    if let Some(premier) = bilan.generation.first() {
        return Err(ErreurApi::regle(premier.code, premier.message.clone())
            .avec_donnees(json!({ "blocking": bilan.generation })));
    }
    if !dossier.periodes_ouvertes().is_empty() && !demande.allow_open_period {
        return Err(ErreurApi::conflit(
            "PERIOD_OPEN",
            "La période n'est pas clôturée. Clôturez-la, ou confirmez une génération provisoire.",
        ));
    }

    let auteur = nom_auteur(&mut op).await?;
    let maintenant = Utc::now().trunc_subsecs(0);
    let (mut nouveaux, mut remplaces) = (Vec::new(), Vec::new());
    let (mut inchanges, mut publies) = (0, 0);
    let mut sans_resultat = Vec::new();
    for bulletin in bulletins {
        let Some(mut contenu) = bulletin.contenu else {
            sans_resultat.push(reference(&bulletin.eleve));
            continue;
        };
        contenu.generated_at = maintenant;
        contenu.generated_by.clone_from(&auteur);
        let existant = dossier.existants.get(&bulletin.eleve.enrollment_id);
        let Some(existant) = existant else {
            nouveaux.push(Ecriture {
                id: Uuid::now_v7(),
                conduite: None,
                application: None,
                contenu,
                version: 0,
            });
            continue;
        };
        if !existant.en_preparation() {
            publies += 1;
            continue;
        }
        let ancien: Option<Instantane> = serde_json::from_value(existant.snapshot.clone()).ok();
        contenu.number.clone_from(&existant.number);
        contenu.revision = existant.revision;
        contenu.amendment = ancien.as_ref().and_then(|ancien| ancien.amendment.clone());
        apprecier(
            &mut contenu,
            &dossier.modele.reglages,
            existant.conduct.as_deref(),
            existant.application.as_deref(),
        );
        let identique = ancien.is_some_and(|ancien| {
            ancien.memes_resultats(&contenu)
                && ancien.template_checksum == contenu.template_checksum
                && (&ancien.conduct, &ancien.application)
                    == (&contenu.conduct, &contenu.application)
        });
        if identique {
            inchanges += 1;
        } else {
            remplaces.push(Ecriture {
                id: existant.id,
                conduite: existant.conduct.clone(),
                application: existant.application.clone(),
                contenu,
                version: existant.version,
            });
        }
    }

    if !nouveaux.is_empty() || !remplaces.is_empty() {
        let numeros: Vec<String> = sqlx::query_scalar(
            "SELECT prochain_numero($1, 'report_card', $2) FROM generate_series(1, $3)",
        )
        .bind(op.acteur.tenant_id())
        .bind(dossier.etablissement.jour.year())
        .bind(i32::try_from(nouveaux.len()).unwrap_or(i32::MAX))
        .fetch_all(&mut *op)
        .await?;
        for (ecriture, numero) in nouveaux.iter_mut().zip(numeros) {
            ecriture.contenu.number = numero;
        }
        let modele = dossier.modele.enregistrer_si_absent(&mut op).await?;
        inserer(&mut op, &dossier, modele, &nouveaux).await?;
        remplacer(&mut op, &dossier, modele, &remplaces).await?;
        op.auditer(
            "reportcard.generated",
            "class",
            Some(dossier.classe.id),
            None,
            Some(&json!({
                "type": dossier.genre,
                "period_id": demande.period_id,
                "created": nouveaux.len(),
                "updated": remplaces.len(),
                "provisional": !dossier.periodes_ouvertes().is_empty(),
            })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({
        "type": dossier.genre,
        "class_id": dossier.classe.id,
        "period_id": demande.period_id,
        "created": nouveaux.len(),
        "updated": remplaces.len(),
        "unchanged": inchanges,
        "already_published": publies,
        "without_result": sans_resultat,
        "provisional": !dossier.periodes_ouvertes().is_empty(),
    }))
    .into_response())
}
