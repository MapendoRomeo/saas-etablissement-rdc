//! Relecture, publication et avenants (US-12-05, US-12-07).
//!
//! Un lot est publié en entier ou pas du tout. Avant de figer un bulletin, on
//! le recompose : s'il ne correspond plus aux résultats actuels, il faut le
//! régénérer. Un avenant laisse l'ancien bulletin visible des familles jusqu'à
//! sa propre publication, puis le remplace.

use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{SubsecRound as _, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{bulletin_introuvable, exiger_classe};
use crate::composition::composer;
use crate::controles::resultats_perimes;
use crate::dossier::Dossier;
use crate::generation::{Ecriture, apprecier, inserer, nom_auteur, verrouiller};
use crate::instantane::{Avenant, Genre, Instantane, Publication, empreinte};
use crate::lecture::detailler;
use crate::modele::{Echelon, Modele};

const LOT_MAX: usize = 200;

#[derive(Debug, Deserialize)]
pub struct Lot {
    ids: Vec<Uuid>,
    /// Confirme la publication de bulletins à notes manquantes.
    #[serde(default)]
    accept_incomplete: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct Fiche {
    id: Uuid,
    enrollment_id: Uuid,
    student_id: Uuid,
    class_id: Uuid,
    period_id: Option<Uuid>,
    number: String,
    revision: i32,
    status: String,
    supersedes_id: Option<Uuid>,
    template_id: Uuid,
    conduct: Option<String>,
    application: Option<String>,
    snapshot: Value,
    version: i64,
}

impl Fiche {
    fn instantane(&self) -> Result<Instantane, ErreurApi> {
        serde_json::from_value(self.snapshot.clone()).map_err(|err| ErreurApi::interne(&err))
    }

    fn reference(&self) -> Value {
        json!({
            "id": self.id, "number": self.number,
            "display_name": self.snapshot["student"]["display_name"],
        })
    }
}

/// Verrouille les bulletins et vérifie que chacun est dans le périmètre de
/// `permission`.
async fn verrouiller_fiches(
    op: &mut Operation<'_>,
    permission: &str,
    ids: &[Uuid],
) -> Result<Vec<Fiche>, ErreurApi> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > LOT_MAX {
        return Err(ErreurApi::validation(vec![format!(
            "ids : choisissez entre 1 et {LOT_MAX} bulletins."
        )]));
    }
    let perimetre = op.perimetre(permission).await?;
    let fiches: Vec<Fiche> = sqlx::query_as(
        "SELECT rc.id, rc.enrollment_id, e.student_id, rc.class_id, rc.period_id, rc.number,
                rc.revision, rc.status, rc.supersedes_id, rc.template_id, rc.conduct,
                rc.application, rc.snapshot, rc.version
         FROM report_cards rc
         JOIN enrollments e ON e.tenant_id = rc.tenant_id AND e.id = rc.enrollment_id
         WHERE rc.tenant_id = $1 AND rc.id = ANY($2)
         ORDER BY rc.id FOR UPDATE OF rc",
    )
    .bind(op.acteur.tenant_id())
    .bind(&ids)
    .fetch_all(&mut **op)
    .await?;
    let couvertes = fiches
        .iter()
        .all(|fiche| perimetre.complet || perimetre.classes.contains(&fiche.class_id));
    if fiches.len() == ids.len() && couvertes {
        Ok(fiches)
    } else {
        Err(bulletin_introuvable())
    }
}

/// Refuse un lot dont certains bulletins sont dans un autre état.
fn refuser(
    fiches: &[Fiche],
    code: &'static str,
    message: &'static str,
    exclu: impl Fn(&Fiche) -> bool,
) -> Result<(), ErreurApi> {
    let fautifs: Vec<Value> = fiches
        .iter()
        .filter(|fiche| exclu(fiche))
        .map(Fiche::reference)
        .collect();
    if fautifs.is_empty() {
        Ok(())
    } else {
        Err(ErreurApi::conflit(code, message)
            .avec_donnees(json!({ "count": fautifs.len(), "report_cards": fautifs })))
    }
}

const DEJA_PUBLIE: &str = "Un bulletin publié ne se modifie plus. Corrigez-le par un avenant.";

fn figee(fiche: &Fiche) -> bool {
    matches!(fiche.status.as_str(), "published" | "amended")
}

pub async fn relire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(lot): Corps<Lot>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.generate").await?;
    let fiches = verrouiller_fiches(&mut op, "reportcard.generate", &lot.ids).await?;
    refuser(&fiches, "REPORTCARD_ALREADY_PUBLISHED", DEJA_PUBLIE, figee)?;
    let a_relire: Vec<&Fiche> = fiches.iter().filter(|f| f.status != "reviewed").collect();
    let ids: Vec<Uuid> = a_relire.iter().map(|fiche| fiche.id).collect();
    sqlx::query(
        "UPDATE report_cards
         SET status = 'reviewed', reviewed_by = $3, reviewed_at = now(), updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(op.acteur.tenant_id())
    .bind(&ids)
    .bind(op.acteur.user_id())
    .execute(&mut *op)
    .await?;
    for fiche in &a_relire {
        op.auditer(
            "reportcard.reviewed",
            "report_card",
            Some(fiche.id),
            Some(&json!({ "status": fiche.status })),
            Some(&json!({ "status": "reviewed", "number": fiche.number })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "reviewed": ids.len(), "ids": lot.ids })).into_response())
}

/// Recompose les bulletins d'une classe et refuse ceux qui ont changé.
async fn verifier_actualite(
    op: &mut Operation<'_>,
    classe: Uuid,
    periode: Option<Uuid>,
    fiches: &[&Fiche],
) -> Result<Dossier, ErreurApi> {
    let inscriptions: Vec<Uuid> = fiches.iter().map(|fiche| fiche.enrollment_id).collect();
    let dossier = Dossier::charger(op, classe, periode, &inscriptions).await?;
    let ouvertes: Vec<&str> = dossier
        .periodes_ouvertes()
        .iter()
        .map(|periode| periode.name.as_str())
        .collect();
    if !ouvertes.is_empty() {
        return Err(ErreurApi::conflit(
            "PERIOD_OPEN",
            format!(
                "Clôturez d'abord : {}. Une période encore ouverte peut recevoir des notes.",
                ouvertes.join(", ")
            ),
        ));
    }
    if dossier.decision.is_none() {
        return Err(ErreurApi::regle(
            "DECISION_RULE_MISSING",
            "Définissez d'abord la règle de décision de cette classe (seuils et libellés).",
        ));
    }
    if resultats_perimes(op, &dossier).await? > 0 {
        return Err(ErreurApi::conflit(
            "RESULTS_OUTDATED",
            "Des notes, des coefficients ou la composition de la classe ont changé depuis le \
             dernier calcul. Recalculez les résultats, puis régénérez les bulletins.",
        ));
    }
    let actuels: HashMap<Uuid, Instantane> = composer(&dossier)
        .into_iter()
        .filter_map(|bulletin| Some((bulletin.eleve.enrollment_id, bulletin.contenu?)))
        .collect();
    let mut depasses = Vec::new();
    for fiche in fiches {
        let fige = fiche.instantane()?;
        let a_jour = actuels
            .get(&fiche.enrollment_id)
            .is_some_and(|actuel| actuel.memes_resultats(&fige));
        if !a_jour {
            depasses.push(fiche.reference());
        }
    }
    if depasses.is_empty() {
        Ok(dossier)
    } else {
        Err(ErreurApi::conflit(
            "REPORTCARD_OUTDATED",
            "Les résultats, la classe ou le modèle ont changé depuis la génération. Régénérez \
             les bulletins, relisez-les, puis publiez.",
        )
        .avec_donnees(json!({ "count": depasses.len(), "report_cards": depasses })))
    }
}

pub async fn publier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(lot): Corps<Lot>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.publish").await?;
    let fiches = verrouiller_fiches(&mut op, "reportcard.publish", &lot.ids).await?;
    refuser(&fiches, "REPORTCARD_ALREADY_PUBLISHED", DEJA_PUBLIE, figee)?;
    refuser(
        &fiches,
        "REPORTCARD_NOT_REVIEWED",
        "Relisez et validez ces bulletins avant de les publier.",
        |fiche| fiche.status != "reviewed",
    )?;
    if !lot.accept_incomplete {
        refuser(
            &fiches,
            "REPORTCARD_INCOMPLETE",
            "Des notes manquent sur ces bulletins. Complétez-les, ou confirmez leur publication \
             en l'état.",
            |fiche| {
                fiche
                    .instantane()
                    .is_ok_and(|contenu| contenu.result.incomplet())
            },
        )?;
    }

    let mut groupes: BTreeMap<(Uuid, Option<Uuid>), Vec<&Fiche>> = BTreeMap::new();
    for fiche in &fiches {
        groupes
            .entry((fiche.class_id, fiche.period_id))
            .or_default()
            .push(fiche);
    }
    let mut jour = None;
    for ((classe, periode), groupe) in &groupes {
        let dossier = verifier_actualite(&mut op, *classe, *periode, groupe).await?;
        jour = Some(dossier.etablissement.jour);
    }

    let publication = Publication {
        published_at: Utc::now().trunc_subsecs(0),
        published_by: nom_auteur(&mut op).await?,
    };
    let mut lignes = Vec::with_capacity(fiches.len());
    for fiche in &fiches {
        let mut contenu = fiche.instantane()?;
        contenu.issued_on = jour.unwrap_or(contenu.issued_on);
        contenu.publication = Some(publication.clone());
        let contenu = contenu.valeur();
        lignes.push(json!({
            "id": fiche.id, "version": fiche.version, "checksum": empreinte(&contenu),
            "snapshot": contenu,
        }));
    }
    let remplaces: Vec<Uuid> = fiches
        .iter()
        .filter_map(|fiche| fiche.supersedes_id)
        .collect();
    // L'ancienne version cède sa place avant : une seule est publiée à la fois.
    let amendes = sqlx::query(
        "UPDATE report_cards SET status = 'amended', updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = ANY($2) AND status = 'published'",
    )
    .bind(op.acteur.tenant_id())
    .bind(&remplaces)
    .execute(&mut *op)
    .await?;
    let publies = sqlx::query(
        "UPDATE report_cards r
         SET status = 'published', snapshot = l.snapshot, checksum = l.checksum,
             published_by = $2, published_at = $3, updated_at = now(), version = r.version + 1
         FROM jsonb_to_recordset($4) AS l(id uuid, version bigint, snapshot jsonb, checksum text)
         WHERE r.tenant_id = $1 AND r.id = l.id AND r.version = l.version",
    )
    .bind(op.acteur.tenant_id())
    .bind(op.acteur.user_id())
    .bind(publication.published_at)
    .bind(Value::Array(lignes))
    .execute(&mut *op)
    .await?;
    if publies.rows_affected() != fiches.len() as u64
        || amendes.rows_affected() != remplaces.len() as u64
    {
        return Err(ErreurApi::version_perimee());
    }
    // À partir d'ici, ces versions du modèle ne changent plus.
    let modeles: Vec<Uuid> = fiches.iter().map(|fiche| fiche.template_id).collect();
    sqlx::query(
        "UPDATE report_card_templates SET used_at = now(), updated_at = now()
         WHERE tenant_id = $1 AND id = ANY($2) AND used_at IS NULL",
    )
    .bind(op.acteur.tenant_id())
    .bind(&modeles)
    .execute(&mut *op)
    .await?;
    for fiche in &fiches {
        op.auditer(
            "reportcard.published",
            "report_card",
            Some(fiche.id),
            Some(&json!({ "status": fiche.status })),
            Some(&json!({
                "status": "published", "number": fiche.number, "revision": fiche.revision,
                "supersedes_id": fiche.supersedes_id,
            })),
        )
        .await?;
    }
    let prevenus = prevenir_familles(&mut op, &fiches).await?;
    op.valider().await?;
    Ok(Json(json!({
        "published": fiches.len(),
        "amended": remplaces.len(),
        "notified_accounts": prevenus,
        "ids": fiches.iter().map(|fiche| fiche.id).collect::<Vec<_>>(),
    }))
    .into_response())
}

/// Une notification par élève, à son compte et à ceux de ses tuteurs vérifiés.
/// Aucune note dans le texte.
async fn prevenir_familles(op: &mut Operation<'_>, fiches: &[Fiche]) -> Result<u64, ErreurApi> {
    let eleves: Vec<Uuid> = fiches.iter().map(|fiche| fiche.student_id).collect();
    let comptes: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT s.id, p.user_id
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = ANY($2) AND p.user_id IS NOT NULL
         UNION
         SELECT gs.student_id, p.user_id
         FROM guardian_students gs
         JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
         JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
         WHERE gs.tenant_id = $1 AND gs.student_id = ANY($2) AND gs.status = 'active'
           AND gs.verified_at IS NOT NULL AND g.status = 'active' AND p.user_id IS NOT NULL",
    )
    .bind(op.acteur.tenant_id())
    .bind(&eleves)
    .fetch_all(&mut **op)
    .await?;
    let mut prevenus = 0;
    for fiche in fiches {
        let destinataires: Vec<Uuid> = comptes
            .iter()
            .filter(|(eleve, _)| *eleve == fiche.student_id)
            .map(|(_, compte)| *compte)
            .collect();
        if destinataires.is_empty() {
            continue;
        }
        let contenu = fiche.instantane()?;
        let objet = contenu.period.map_or_else(
            || format!("bulletin annuel {}", contenu.year.name),
            |periode| format!("bulletin « {} »", periode.name),
        );
        let eleve = contenu.student.display_name;
        let (type_code, titre, corps) = if fiche.supersedes_id.is_some() {
            (
                "reportcard.amended",
                "Bulletin corrigé",
                format!("Une version corrigée du {objet} de {eleve} est disponible."),
            )
        } else {
            (
                "reportcard.published",
                "Bulletin disponible",
                format!("Le {objet} de {eleve} est disponible."),
            )
        };
        prevenus += op
            .notifier(
                &destinataires,
                &Notification {
                    type_code,
                    titre,
                    corps: &corps,
                    lien: Some("/famille"),
                    donnees: json!({
                        "report_card_id": fiche.id, "student_id": fiche.student_id,
                    }),
                },
            )
            .await?;
    }
    Ok(prevenus)
}

#[derive(Debug, Deserialize)]
pub struct DemandeAvenant {
    reason: String,
}

/// `BUL-2026-00012` puis `BUL-2026-00012-R2` : le lien entre les versions se
/// lit sur le papier.
fn numero_revise(numero: &str, revision: i32) -> String {
    let base = match numero.rsplit_once("-R") {
        Some((base, suffixe)) if suffixe.chars().all(|c| c.is_ascii_digit()) => base,
        _ => numero,
    };
    format!("{base}-R{revision}")
}

pub async fn amender(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(demande): Corps<DemandeAvenant>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.publish").await?;
    let motif = demande
        .reason
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !(5..=500).contains(&motif.chars().count()) {
        return Err(ErreurApi::validation(vec![
            "reason : expliquez la correction en 5 à 500 caractères.".to_owned(),
        ]));
    }
    let fiches = verrouiller_fiches(&mut op, "reportcard.publish", &[id]).await?;
    let fiche = &fiches[0];
    refuser(
        &fiches,
        "REPORTCARD_NOT_PUBLISHED",
        "Seul un bulletin publié se corrige par un avenant.",
        |fiche| fiche.status != "published",
    )?;
    verrouiller(&mut op, fiche.class_id, fiche.period_id).await?;
    let mut dossier = Dossier::charger(
        &mut op,
        fiche.class_id,
        fiche.period_id,
        &[fiche.enrollment_id],
    )
    .await?;
    let en_cours = dossier
        .existants
        .get(&fiche.enrollment_id)
        .filter(|e| e.en_preparation());
    if let Some(en_cours) = en_cours {
        return Err(ErreurApi::conflit(
            "AMENDMENT_IN_PROGRESS",
            "Une version corrigée de ce bulletin est déjà en préparation.",
        )
        .avec_donnees(json!({ "id": en_cours.id })));
    }
    let mut contenu = composer(&dossier)
        .into_iter()
        .find(|bulletin| bulletin.eleve.enrollment_id == fiche.enrollment_id)
        .and_then(|bulletin| bulletin.contenu)
        .ok_or_else(|| {
            ErreurApi::regle(
                "NO_RESULTS",
                "Cet élève n'a plus aucun résultat pour cette période : recalculez-les.",
            )
        })?;
    contenu.revision = fiche.revision + 1;
    contenu.number = numero_revise(&fiche.number, contenu.revision);
    contenu.amendment = Some(Avenant {
        supersedes_id: fiche.id,
        supersedes_number: fiche.number.clone(),
        reason: motif.clone(),
    });
    contenu.generated_at = Utc::now().trunc_subsecs(0);
    contenu.generated_by = nom_auteur(&mut op).await?;
    apprecier(
        &mut contenu,
        &dossier.modele.reglages,
        fiche.conduct.as_deref(),
        fiche.application.as_deref(),
    );
    let ancien = fiche.instantane()?;
    let resume = |bulletin: &Instantane| {
        json!({
            "number": bulletin.number, "revision": bulletin.revision,
            "percentage": bulletin.result.percentage, "rank": bulletin.result.rank,
            "decision": bulletin.decision.as_ref().map(|decision| &decision.label),
        })
    };
    let (avant, mut apres) = (resume(&ancien), resume(&contenu));
    apres["reason"] = json!(motif);
    let nouvel_id = Uuid::now_v7();
    let modele = dossier.modele.enregistrer_si_absent(&mut op).await?;
    let ecriture = Ecriture {
        id: nouvel_id,
        conduite: fiche.conduct.clone(),
        application: fiche.application.clone(),
        contenu,
        version: 0,
    };
    inserer(&mut op, &dossier, modele, &[ecriture]).await?;
    op.auditer(
        "reportcard.amended",
        "report_card",
        Some(nouvel_id),
        Some(&avant),
        Some(&apres),
    )
    .await?;
    let corps = detailler(&mut op, nouvel_id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieAppreciation {
    #[serde(default)]
    conduct: Option<String>,
    #[serde(default)]
    application: Option<String>,
    version: i64,
}

/// Valeur saisie, réduite ; elle doit appartenir à l'échelle si l'école en a
/// une.
fn valeur_admise(
    erreurs: &mut Vec<String>,
    champ: &str,
    valeur: Option<String>,
    echelle: &[Echelon],
) -> Option<String> {
    let valeur = valeur?.split_whitespace().collect::<Vec<_>>().join(" ");
    if valeur.is_empty() {
        return None;
    }
    if !echelle.is_empty() && !echelle.iter().any(|echelon| echelon.code == valeur) {
        erreurs.push(format!("{champ} : choisissez une valeur de l'échelle."));
    } else if valeur.chars().count() > 60 {
        erreurs.push(format!("{champ} : 60 caractères au plus."));
    }
    Some(valeur)
}

pub async fn saisir_appreciation(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieAppreciation>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.generate").await?;
    let fiches = verrouiller_fiches(&mut op, "reportcard.generate", &[id]).await?;
    let fiche = &fiches[0];
    refuser(&fiches, "REPORTCARD_ALREADY_PUBLISHED", DEJA_PUBLIE, figee)?;
    if fiche.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let reglages = Modele::charger(&mut op).await?.reglages;
    let mut erreurs = Vec::new();
    let conduite = valeur_admise(
        &mut erreurs,
        "conduct",
        saisie.conduct,
        &reglages.conduct_scale,
    );
    let application = valeur_admise(
        &mut erreurs,
        "application",
        saisie.application,
        &reglages.application_scale,
    );
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    if (&conduite, &application) != (&fiche.conduct, &fiche.application) {
        let mut contenu = fiche.instantane()?;
        apprecier(
            &mut contenu,
            &reglages,
            conduite.as_deref(),
            application.as_deref(),
        );
        let contenu = contenu.valeur();
        // Un bulletin relu puis modifié doit être relu à nouveau.
        sqlx::query(
            "UPDATE report_cards
             SET conduct = $3, application = $4, snapshot = $5, checksum = $6,
                 status = 'generated', reviewed_by = NULL, reviewed_at = NULL,
                 updated_at = now(), version = version + 1
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(op.acteur.tenant_id())
        .bind(id)
        .bind(&conduite)
        .bind(&application)
        .bind(&contenu)
        .bind(empreinte(&contenu))
        .execute(&mut *op)
        .await?;
        op.auditer(
            "reportcard.appraised",
            "report_card",
            Some(id),
            Some(&json!({ "conduct": fiche.conduct, "application": fiche.application })),
            Some(&json!({ "conduct": conduite, "application": application })),
        )
        .await?;
    }
    let corps = detailler(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Synthèse annuelle d'une classe, calculée à la demande : elle montre où en
/// est l'année avant de générer les bulletins annuels (US-12-08).
pub async fn synthese(
    acteur: Acteur,
    State(etat): State<AppState>,
    axum::extract::Query(cible): axum::extract::Query<ClasseDemandee>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.generate").await?;
    exiger_classe(&mut op, "reportcard.generate", cible.class_id).await?;
    let dossier = Dossier::charger(&mut op, cible.class_id, None, &[]).await?;
    op.valider().await?;
    let items: Vec<Value> = composer(&dossier)
        .into_iter()
        .map(|bulletin| {
            let existant = dossier.existants.get(&bulletin.eleve.enrollment_id);
            let contenu = bulletin.contenu.as_ref();
            json!({
                "enrollment_id": bulletin.eleve.enrollment_id,
                "student": crate::controles::reference(&bulletin.eleve),
                "semesters": contenu.and_then(|c| c.annual.as_ref()).map(|a| &a.semesters),
                "percentage": contenu.map(|c| c.result.percentage),
                "rank": contenu.and_then(|c| c.result.rank),
                "decision": contenu.and_then(|c| c.decision.as_ref()).map(|d| &d.label),
                "report_card": existant.map(|e| json!({
                    "id": e.id, "number": e.number, "status": e.status, "revision": e.revision,
                })),
            })
        })
        .collect();
    let regle = dossier.modele.regle_annuelle;
    Ok(Json(json!({
        "class": { "id": dossier.classe.id, "display_name": dossier.classe.display_name },
        "year": { "id": dossier.classe.academic_year_id, "name": dossier.classe.year_name },
        "type": Genre::Annual,
        "rule": regle.code(),
        "rule_label": regle.libelle(),
        "semesters": dossier.blocs.iter().map(|bloc| json!({
            "id": bloc.id, "name": bloc.name, "status": bloc.status,
            "has_results": dossier.resultats.keys().any(|(_, periode, _)| *periode == bloc.id),
        })).collect::<Vec<_>>(),
        "items": items,
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
pub struct ClasseDemandee {
    class_id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_numero_d_un_avenant_garde_celui_d_origine() {
        assert_eq!(numero_revise("BUL-2026-00012", 2), "BUL-2026-00012-R2");
        assert_eq!(numero_revise("BUL-2026-00012-R2", 3), "BUL-2026-00012-R3");
        assert_eq!(numero_revise("BUL-RDC-7", 2), "BUL-RDC-7-R2");
    }
}
