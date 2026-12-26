//! Contrôles avant génération et publication (US-12-02, US-12-04).
//!
//! Un contrôle **bloquant** empêche l'opération ; un **avertissement** la
//! laisse possible. Chacun dit quoi corriger et mène à l'écran concerné.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::exiger_classe;
use crate::composition::{Bulletin, composer};
use crate::dossier::{Dossier, Eleve};
use crate::instantane::{Genre, Instantane};
use crate::modele::CoursSansNote;

/// Élèves cités dans un contrôle ; au-delà, seul le nombre est donné.
const CITES: usize = 60;

#[derive(Debug, Clone, Serialize)]
pub struct Controle {
    pub code: &'static str,
    pub message: String,
    pub count: usize,
    /// Écran où corriger.
    pub href: Option<String>,
    pub students: Vec<Value>,
}

impl Controle {
    fn nouveau(code: &'static str, message: impl Into<String>, count: usize) -> Self {
        Self {
            code,
            message: message.into(),
            count,
            href: None,
            students: Vec::new(),
        }
    }

    fn vers(mut self, href: impl Into<String>) -> Self {
        self.href = Some(href.into());
        self
    }

    fn pour<'a>(mut self, eleves: impl Iterator<Item = &'a Eleve>) -> Self {
        self.students = eleves.take(CITES).map(reference).collect();
        self
    }
}

pub fn reference(eleve: &Eleve) -> Value {
    json!({ "id": eleve.student_id, "matricule": eleve.matricule, "display_name": eleve.nom() })
}

#[derive(Debug, Default)]
pub struct Bilan {
    /// Empêchent la génération, donc aussi la publication.
    pub generation: Vec<Controle>,
    /// N'empêchent que la publication.
    pub publication: Vec<Controle>,
    pub avertissements: Vec<Controle>,
}

/// Résultats de la classe qui ne correspondent plus à ce qu'ils résument :
///
/// - note ou évaluation publiée après le calcul ;
/// - note d'un élève arrivé d'une autre classe, absente du calcul : elle le suit
///   par l'offre de matière, commune aux deux classes ;
/// - coefficient changé depuis.
///
/// Une période verrouillée garde ses résultats : son coefficient d'alors reste
/// le bon, et une note absente n'y compte que pour la synthèse annuelle.
pub async fn resultats_perimes(
    op: &mut Operation<'_>,
    dossier: &Dossier,
) -> Result<i64, ErreurApi> {
    let blocs: Vec<Uuid> = dossier.blocs.iter().map(|bloc| bloc.id).collect();
    let inscriptions: Vec<Uuid> = dossier.eleves.iter().map(|e| e.enrollment_id).collect();
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM (
             SELECT n.enrollment_id, cours.id, bloc.id
             FROM marks n
             JOIN enrollments i ON i.tenant_id = n.tenant_id AND i.id = n.enrollment_id
             JOIN evaluations ev ON ev.tenant_id = n.tenant_id AND ev.id = n.evaluation_id
              AND ev.status = 'published'
             JOIN evaluation_categories k ON k.tenant_id = ev.tenant_id AND k.id = ev.category_id
             JOIN academic_periods pe ON pe.tenant_id = ev.tenant_id AND pe.id = ev.period_id
             JOIN academic_periods bloc ON bloc.tenant_id = pe.tenant_id AND bloc.id = ANY($2)
              AND bloc.id IN (pe.id, pe.parent_period_id)
             JOIN class_subjects origine
               ON origine.tenant_id = ev.tenant_id AND origine.id = ev.class_subject_id
             JOIN class_subjects cours ON cours.tenant_id = origine.tenant_id
              AND cours.subject_offering_id = origine.subject_offering_id
              AND cours.class_id = $4 AND cours.active
             LEFT JOIN subject_results r
               ON r.tenant_id = n.tenant_id AND r.enrollment_id = n.enrollment_id
              AND r.class_subject_id = cours.id AND r.period_id = bloc.id
             WHERE n.tenant_id = $1 AND n.enrollment_id = ANY($3)
               AND (n.updated_at > r.computed_at
                    OR (r.id IS NULL AND n.score IS NOT NULL AND k.kind <> 'remedial'
                        AND i.class_id = $4 AND i.status IN ('active', 'completed')
                        AND (bloc.status <> 'locked' OR $5)))
             UNION
             SELECT r.enrollment_id, r.class_subject_id, r.period_id
             FROM subject_results r
             JOIN academic_periods bloc ON bloc.tenant_id = r.tenant_id AND bloc.id = r.period_id
             JOIN class_subjects cours ON cours.tenant_id = r.tenant_id
              AND cours.id = r.class_subject_id AND cours.class_id = $4 AND cours.active
             JOIN subject_offerings o
               ON o.tenant_id = cours.tenant_id AND o.id = cours.subject_offering_id
             WHERE r.tenant_id = $1 AND r.period_id = ANY($2) AND r.enrollment_id = ANY($3)
               AND ((bloc.status <> 'locked'
                     AND r.coefficient <> coalesce(cours.coefficient_override, o.coefficient))
                    OR EXISTS (
                        SELECT 1 FROM evaluations ev
                        JOIN academic_periods pe
                          ON pe.tenant_id = ev.tenant_id AND pe.id = ev.period_id
                         AND r.period_id IN (pe.id, pe.parent_period_id)
                        WHERE ev.tenant_id = r.tenant_id AND ev.class_subject_id = cours.id
                          AND ev.status = 'published' AND ev.published_at > r.computed_at))
         ) perimes",
    )
    .bind(op.acteur.tenant_id())
    .bind(&blocs)
    .bind(&inscriptions)
    .bind(dossier.classe.id)
    .bind(dossier.genre == Genre::Annual)
    .fetch_one(&mut **op)
    .await?)
}

/// Bulletins publiés qui ne correspondent plus aux résultats actuels.
fn publies_depasses<'a>(dossier: &'a Dossier, bulletins: &'a [Bulletin]) -> Vec<&'a Eleve> {
    bulletins
        .iter()
        .filter(|bulletin| {
            let Some(existant) = dossier.existants.get(&bulletin.eleve.enrollment_id) else {
                return false;
            };
            if existant.status != "published" {
                return false;
            }
            let fige: Option<Instantane> = serde_json::from_value(existant.snapshot.clone()).ok();
            match (fige, &bulletin.contenu) {
                (Some(fige), Some(actuel)) => {
                    fige.result != actuel.result || fige.blocks != actuel.blocks
                }
                _ => true,
            }
        })
        .map(|bulletin| &bulletin.eleve)
        .collect()
}

pub fn controler(dossier: &Dossier, bulletins: &[Bulletin], perimes: i64) -> Bilan {
    let mut bilan = Bilan::default();
    let classe = dossier.classe.id;
    let periode = dossier.blocs.first().map(|bloc| bloc.id);
    let resultats = match periode {
        Some(periode) => {
            format!("/enseignement/resultats?class_id={classe}&period_id={periode}")
        }
        None => "/enseignement/resultats".to_owned(),
    };

    if dossier.eleves.is_empty() {
        bilan.generation.push(
            Controle::nouveau("NO_STUDENTS", "Aucun élève inscrit dans cette classe.", 0)
                .vers("/eleves/inscriptions"),
        );
    }
    if dossier.cours.is_empty() {
        bilan.generation.push(
            Controle::nouveau("NO_SUBJECTS", "Aucun cours actif dans cette classe.", 0)
                .vers(format!("/scolarite/classes/{classe}")),
        );
    }
    if dossier.blocs.is_empty() {
        bilan.generation.push(
            Controle::nouveau("NO_PERIODS", "Aucune période définie pour cette année.", 0)
                .vers("/configuration/annees"),
        );
    }
    let sans_resultats: Vec<&str> = dossier
        .blocs
        .iter()
        .filter(|bloc| {
            !dossier
                .resultats
                .keys()
                .any(|(_, periode, _)| *periode == bloc.id)
        })
        .map(|bloc| bloc.name.as_str())
        .collect();
    if bilan.generation.is_empty() && !sans_resultats.is_empty() {
        bilan.generation.push(
            Controle::nouveau(
                "NO_RESULTS",
                format!(
                    "Aucun résultat calculé pour : {}. Publiez les évaluations, puis calculez \
                     les résultats.",
                    sans_resultats.join(", ")
                ),
                sans_resultats.len(),
            )
            .vers(resultats.clone()),
        );
    }
    let ouvertes = dossier.periodes_ouvertes();
    if !ouvertes.is_empty() {
        let noms: Vec<&str> = ouvertes
            .iter()
            .map(|periode| periode.name.as_str())
            .collect();
        bilan.publication.push(
            Controle::nouveau(
                "PERIOD_OPEN",
                format!(
                    "Période non clôturée : {}. Des notes peuvent encore changer.",
                    noms.join(", ")
                ),
                ouvertes.len(),
            )
            .vers("/configuration/annees"),
        );
    }
    if dossier.decision.is_none() {
        bilan.publication.push(
            Controle::nouveau(
                "DECISION_RULE_MISSING",
                "Aucune règle de décision (seuils et libellés) n'est définie pour cette classe.",
                0,
            )
            .vers("/configuration/notation"),
        );
    }
    if perimes > 0 {
        bilan.publication.push(
            Controle::nouveau(
                "RESULTS_OUTDATED",
                "Des notes, des coefficients ou la composition de la classe ont changé depuis le \
                 dernier calcul des résultats. Recalculez-les.",
                usize::try_from(perimes).unwrap_or(usize::MAX),
            )
            .vers(resultats.clone()),
        );
    }

    if dossier.modele.reglages.ungraded_subjects == CoursSansNote::Block {
        let fautifs: Vec<(&Eleve, Vec<&str>)> = bulletins
            .iter()
            .filter_map(|b| Some((&b.eleve, b.contenu.as_ref()?.cours_sans_note())))
            .filter(|(_, cours)| !cours.is_empty())
            .collect();
        if !fautifs.is_empty() {
            let cours: BTreeSet<&str> = fautifs.iter().flat_map(|(_, c)| c).copied().collect();
            bilan.publication.push(
                Controle::nouveau(
                    "SUBJECT_UNGRADED",
                    format!(
                        "Cours obligatoire sans aucune note : {}. Le modèle de bulletin refuse \
                         alors la publication.",
                        cours.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                    fautifs.len(),
                )
                .vers(resultats.clone())
                .pour(fautifs.into_iter().map(|(eleve, _)| eleve)),
            );
        }
    }

    if !dossier.resultats.is_empty() {
        let absents: Vec<&Eleve> = bulletins
            .iter()
            .filter(|bulletin| bulletin.contenu.is_none())
            .map(|bulletin| &bulletin.eleve)
            .collect();
        if !absents.is_empty() {
            bilan.avertissements.push(
                Controle::nouveau(
                    "STUDENT_WITHOUT_RESULT",
                    "Élèves sans aucune note : ils n'auront pas de bulletin.",
                    absents.len(),
                )
                .vers(resultats.clone())
                .pour(absents.into_iter()),
            );
        }
        let incomplets: Vec<&Bulletin> = bulletins
            .iter()
            .filter(|b| {
                b.contenu
                    .as_ref()
                    .is_some_and(|contenu| contenu.result.incomplet())
            })
            .collect();
        if !incomplets.is_empty() {
            bilan.avertissements.push(
                Controle::nouveau(
                    "MISSING_MARKS",
                    "Bulletins incomplets : notes manquantes ou cours sans note, affichés « — » \
                     et exclus des totaux.",
                    incomplets.len(),
                )
                .vers(resultats)
                .pour(incomplets.iter().map(|bulletin| &bulletin.eleve)),
            );
        }
    }
    let depasses = publies_depasses(dossier, bulletins);
    if !depasses.is_empty() {
        bilan.avertissements.push(
            Controle::nouveau(
                "PUBLISHED_OUTDATED",
                "Bulletins publiés qui ne correspondent plus aux résultats actuels : corrigez-les \
                 par un avenant.",
                depasses.len(),
            )
            .pour(depasses.into_iter()),
        );
    }
    if dossier.etablissement.name.is_none() {
        bilan.avertissements.push(
            Controle::nouveau(
                "SCHOOL_IDENTITY_MISSING",
                "L'identité de l'établissement n'est pas renseignée : l'en-tête sera incomplet.",
                0,
            )
            .vers("/configuration/etablissement"),
        );
    }
    if dossier.classe.titulaire().is_none() {
        bilan.avertissements.push(
            Controle::nouveau(
                "HOMEROOM_TEACHER_MISSING",
                "Aucun titulaire pour cette classe : son nom manquera sous la signature.",
                0,
            )
            .vers("/personnel/affectations"),
        );
    }
    if dossier.assiduite.values().all(|bilan| bilan.calls == 0) && !dossier.eleves.is_empty() {
        bilan.avertissements.push(Controle::nouveau(
            "NO_ATTENDANCE",
            "Aucun appel validé sur la période : les absences seront indiquées « non suivies ».",
            0,
        ));
    }
    bilan
}

#[derive(Debug, Deserialize)]
pub struct Cible {
    pub class_id: Uuid,
    /// Absente : bulletins annuels.
    pub period_id: Option<Uuid>,
}

pub async fn verifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(cible): Query<Cible>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.generate").await?;
    exiger_classe(&mut op, "reportcard.generate", cible.class_id).await?;
    let dossier = Dossier::charger(&mut op, cible.class_id, cible.period_id, &[]).await?;
    let perimes = resultats_perimes(&mut op, &dossier).await?;
    op.valider().await?;

    let bulletins = composer(&dossier);
    let bilan = controler(&dossier, &bulletins, perimes);
    let compter = |statuts: &[&str]| {
        dossier
            .existants
            .values()
            .filter(|e| statuts.contains(&e.status.as_str()))
            .count()
    };
    let bloquants: Vec<&Controle> = bilan.generation.iter().chain(&bilan.publication).collect();
    Ok(Json(json!({
        "class": { "id": dossier.classe.id, "display_name": dossier.classe.display_name },
        "period": dossier.periode.as_ref().map(|periode| json!({
            "id": periode.id, "name": periode.name, "status": periode.status,
        })),
        "type": dossier.genre,
        "can_generate": bilan.generation.is_empty(),
        "can_publish": bloquants.is_empty(),
        "period_open": !dossier.periodes_ouvertes().is_empty(),
        "blocking": bloquants,
        "warnings": bilan.avertissements,
        "summary": {
            "student_count": dossier.eleves.len(),
            "subject_count": dossier.cours.len(),
            "with_result": bulletins.iter().filter(|b| b.contenu.is_some()).count(),
            "generated": compter(&["draft", "generated"]),
            "reviewed": compter(&["reviewed"]),
            "published": compter(&["published"]),
        },
    }))
    .into_response())
}
