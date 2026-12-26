//! Résultats d'une classe : matrice élèves × cours, statistiques et calcul à la
//! demande (US-11-05, US-11-06).

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Perimetre, Resultat};
use uuid::Uuid;

use crate::calcul::{self, LigneResultat, arrondir, arrondir_affichage, comparable};
use crate::dossier::{Comptees, Dossier, InfoCours, classe_introuvable, reserver};
use crate::erreurs::{Echec, PERIODE_VERROUILLEE};

/// Résultat enregistré, relu pour la matrice.
#[derive(sqlx::FromRow)]
struct Enregistre {
    enrollment_id: Uuid,
    class_subject_id: Uuid,
    category_totals: Value,
    total: Decimal,
    max_total: Decimal,
    percentage: Decimal,
    coefficient: Decimal,
    rank: Option<i32>,
    missing_marks: i32,
    computed_at: DateTime<Utc>,
}

impl Enregistre {
    /// Le calcul refait maintenant donnerait-il la même ligne ?
    fn conforme(&self, ligne: &LigneResultat) -> bool {
        ligne.resultat.total.as_ref().is_some_and(|total| {
            comparable(total.total) == comparable(self.total)
                && comparable(total.maximum) == comparable(self.max_total)
                && ligne.coefficient == self.coefficient
                && ligne.rang == self.rank
                && i64::from(ligne.resultat.manquantes) == i64::from(self.missing_marks)
        })
    }
}

/// Détail par catégorie, arrondi pour l'écran ; la base garde la valeur exacte.
fn categories_affichees(detail: &Value) -> Value {
    let mut detail = detail.clone();
    for categorie in detail.as_array_mut().into_iter().flatten() {
        let points: Option<Decimal> = categorie["score"].as_str().and_then(|s| s.parse().ok());
        if let Some(points) = points {
            categorie["score"] = json!(arrondir(points, 2));
        }
    }
    detail
}

/// Ce que l'acteur voit d'une classe.
struct Vue {
    /// Toute la classe : total général et rang compris.
    complete: bool,
    cours: HashSet<Uuid>,
}

impl Vue {
    /// Un enseignant voit ses cours ; le total général, qui résume les autres
    /// cours, est réservé au titulaire et à la direction.
    fn nouvelle(perimetre: &Perimetre, classe: Uuid, cours: &[InfoCours]) -> Self {
        let complete = perimetre.complet || perimetre.classes.contains(&classe);
        Self {
            complete,
            cours: cours
                .iter()
                .filter(|cours| complete || perimetre.couvre_cours(cours.id))
                .map(|cours| cours.id)
                .collect(),
        }
    }
}

fn nom_enseignant(cours: &InfoCours) -> Value {
    match (
        &cours.teacher_id,
        &cours.teacher_last_name,
        &cours.teacher_first_name,
    ) {
        (Some(id), Some(nom), Some(prenom)) => json!({
            "id": id,
            "display_name": nom_affiche(nom, cours.teacher_middle_name.as_deref(), prenom),
        }),
        _ => Value::Null,
    }
}

/// Intervalles de la répartition : l'échelle d'appréciations de l'école, sinon
/// cinq tranches égales.
struct Echelle {
    bornes: Vec<Decimal>,
    libelles: Vec<Option<String>>,
}

async fn echelle(op: &mut Operation<'_>) -> Result<Echelle, ErreurApi> {
    let lignes: Vec<(Decimal, Decimal, String)> = sqlx::query_as(
        "SELECT min_percentage, max_percentage, label FROM appreciation_scales
         WHERE tenant_id = $1 ORDER BY min_percentage",
    )
    .bind(op.acteur.tenant_id())
    .fetch_all(&mut **op)
    .await?;
    if lignes.is_empty() {
        return Ok(Echelle {
            bornes: (0..=5).map(|n| Decimal::from(n * 20)).collect(),
            libelles: vec![None; 5],
        });
    }
    let mut bornes: Vec<Decimal> = lignes.iter().map(|(debut, _, _)| *debut).collect();
    bornes.extend(lignes.last().map(|(_, fin, _)| *fin));
    Ok(Echelle {
        bornes,
        libelles: lignes
            .into_iter()
            .map(|(_, _, libelle)| Some(libelle))
            .collect(),
    })
}

fn decrire_statistiques(
    pourcentages: &[Decimal],
    echelle: &Echelle,
    seuil: Option<Decimal>,
) -> Value {
    let Some(stats) = calcul::statistiques(pourcentages, &echelle.bornes) else {
        return Value::Null;
    };
    let tranches: Vec<Value> = echelle
        .bornes
        .windows(2)
        .zip(&echelle.libelles)
        .zip(&stats.repartition)
        .map(|((bornes, libelle), nombre)| {
            json!({ "from": bornes[0], "to": bornes[1], "label": libelle, "count": nombre })
        })
        .collect();
    json!({
        "count": stats.effectif,
        "average": arrondir_affichage(stats.moyenne),
        "min": arrondir_affichage(stats.minimum),
        "max": arrondir_affichage(stats.maximum),
        "passed": seuil.map(|seuil| pourcentages.iter()
            .filter(|p| comparable(**p) >= seuil).count()),
        "distribution": tranches,
    })
}

/// Matrice élèves × cours d'une période, à partir des résultats enregistrés.
async fn matrice(
    op: &mut Operation<'_>,
    dossier: &Dossier,
    periode: Uuid,
    vue: &Vue,
    eleve: Option<Uuid>,
) -> Result<Value, ErreurApi> {
    let ids: Vec<Uuid> = dossier.cours.iter().map(|cours| cours.id).collect();
    let enregistres: Vec<Enregistre> = sqlx::query_as(
        "SELECT enrollment_id, class_subject_id, category_totals, total, max_total, percentage,
                coefficient, rank, missing_marks, computed_at
         FROM subject_results
         WHERE tenant_id = $1 AND period_id = $2 AND class_subject_id = ANY($3)",
    )
    .bind(op.acteur.tenant_id())
    .bind(periode)
    .bind(&ids)
    .fetch_all(&mut **op)
    .await?;
    let calcule_le = enregistres.iter().map(|ligne| ligne.computed_at).max();
    let enregistres: HashMap<(Uuid, Uuid), Enregistre> = enregistres
        .into_iter()
        .map(|ligne| ((ligne.enrollment_id, ligne.class_subject_id), ligne))
        .collect();
    let actuels = dossier.calculer(periode);
    let notes = actuels
        .iter()
        .filter(|ligne| ligne.resultat.total.is_some())
        .count();
    // Le calcul est refait en mémoire : l'écart avec l'enregistré est exact, et
    // non déduit de dates de modification.
    let perime = notes != enregistres.len()
        || actuels.iter().any(|ligne| {
            ligne.resultat.total.is_some()
                && enregistres
                    .get(&(ligne.inscription, ligne.cours))
                    .is_none_or(|enregistre| !enregistre.conforme(ligne))
        });
    let actuels: HashMap<(Uuid, Uuid), &LigneResultat> = actuels
        .iter()
        .map(|ligne| ((ligne.inscription, ligne.cours), ligne))
        .collect();
    let echelle = echelle(op).await?;

    let generaux: Vec<Option<calcul::TotalGeneral>> = dossier
        .eleves
        .iter()
        .map(|eleve| {
            calcul::total_general(dossier.cours.iter().filter_map(|cours| {
                enregistres
                    .get(&(eleve.enrollment_id, cours.id))
                    .map(|ligne| (ligne.total, ligne.max_total, ligne.coefficient))
            }))
        })
        .collect();
    let candidats: Vec<_> = generaux
        .iter()
        .zip(&dossier.calcul.eleves)
        .map(|(general, eleve)| (general.as_ref().map(|g| g.pourcentage), &eleve.cle))
        .collect();
    let rangs = calcul::classer(&candidats);
    let classes = rangs.iter().flatten().count();

    let etendue = dossier.etendue(periode);
    let cours_visibles: Vec<&InfoCours> = dossier
        .cours
        .iter()
        .filter(|cours| vue.cours.contains(&cours.id))
        .collect();
    let courses: Vec<Value> = cours_visibles
        .iter()
        .map(|cours| {
            let bareme = dossier.bareme(cours);
            let (mut publiees, mut en_attente) = (0, 0);
            for evaluation in &dossier.evaluations {
                if evaluation.class_subject_id == cours.id && etendue.contient(evaluation.period_id)
                {
                    if evaluation.publiee {
                        publiees += 1;
                    } else {
                        en_attente += 1;
                    }
                }
            }
            let pourcentages: Vec<Decimal> = dossier
                .eleves
                .iter()
                .filter_map(|eleve| enregistres.get(&(eleve.enrollment_id, cours.id)))
                .map(|ligne| ligne.percentage)
                .collect();
            let mut alertes = Vec::new();
            if bareme.is_none() {
                alertes.push("SCHEME_MISSING");
            }
            if publiees == 0 {
                alertes.push("NO_PUBLISHED_EVALUATION");
            }
            if en_attente > 0 {
                alertes.push("PENDING_EVALUATIONS");
            }
            json!({
                "class_subject_id": cours.id,
                "subject": { "id": cours.subject_id, "name": cours.subject_name },
                "coefficient": cours.coefficient,
                "is_optional": cours.is_optional,
                "teacher": nom_enseignant(cours),
                "pass_threshold": bareme.map(|bareme| bareme.seuil),
                "published_count": publiees,
                "pending_count": en_attente,
                "warnings": alertes,
                "stats": decrire_statistiques(
                    &pourcentages, &echelle, bareme.map(|bareme| bareme.seuil)),
            })
        })
        .collect();

    let mut manquantes_classe = 0;
    let mut students = Vec::with_capacity(dossier.eleves.len());
    for ((info, general), rang) in dossier.eleves.iter().zip(&generaux).zip(&rangs) {
        let (mut manquantes, mut sans_resultat) = (0_u32, 0);
        let resultats: Vec<Value> = cours_visibles
            .iter()
            .map(|cours| {
                let cle = (info.enrollment_id, cours.id);
                let actuel = actuels.get(&cle).map(|ligne| &ligne.resultat);
                let manque = actuel.map_or(0, |resultat| resultat.manquantes);
                manquantes += manque;
                let enregistre = enregistres.get(&cle);
                if enregistre.is_none() {
                    sans_resultat += 1;
                }
                let seuil = dossier.bareme(cours).map(|bareme| bareme.seuil);
                json!({
                    "class_subject_id": cours.id,
                    "total": enregistre.map(|r| arrondir(r.total, 2)),
                    "max_total": enregistre.map(|r| r.max_total.normalize()),
                    "percentage": enregistre.map(|r| arrondir_affichage(r.percentage)),
                    "passed": enregistre.zip(seuil)
                        .map(|(r, seuil)| comparable(r.percentage) >= seuil),
                    "rank": enregistre.and_then(|r| r.rank),
                    "missing_marks": manque,
                    "absences": actuel.map_or(0, |resultat| resultat.absences),
                    "categories": enregistre.map(|r| categories_affichees(&r.category_totals)),
                })
            })
            .collect();
        manquantes_classe += manquantes;
        if eleve.is_some_and(|voulu| voulu != info.student_id) {
            continue;
        }
        let general = general.as_ref().filter(|_| vue.complete);
        students.push(json!({
            "enrollment_id": info.enrollment_id,
            "student": {
                "id": info.student_id, "matricule": info.matricule,
                "display_name": nom_affiche(
                    &info.last_name, info.middle_name.as_deref(), &info.first_name),
            },
            "percentage": general.map(|g| arrondir_affichage(g.pourcentage)),
            "weighted_points": general.map(|g| arrondir(g.points, 2)),
            "weighted_max": general.map(|g| g.maximum.normalize()),
            "rank": if vue.complete { *rang } else { None },
            "missing_marks": manquantes,
            "courses_without_result": sans_resultat,
            "results": resultats,
        }));
    }
    let pourcentages: Vec<Decimal> = generaux
        .iter()
        .flatten()
        .map(|general| general.pourcentage)
        .collect();
    let info = dossier.periode(periode);
    Ok(json!({
        "class": { "id": dossier.classe.id, "display_name": dossier.classe.display_name },
        "period": info.map(|p| json!({
            "id": p.id, "name": p.name, "status": p.status, "period_type": p.period_type,
            "parent_period_id": p.parent_period_id,
        })),
        "periods": dossier.periodes.iter()
            .map(|p| json!({ "id": p.id, "name": p.name }))
            .collect::<Vec<_>>(),
        "computed_at": calcule_le,
        "stale": perime,
        "full_class": vue.complete,
        "student_count": dossier.eleves.len(),
        "ranked_count": if vue.complete { Some(classes) } else { None },
        "missing_marks": manquantes_classe,
        "stats": if vue.complete {
            decrire_statistiques(&pourcentages, &echelle, None)
        } else {
            Value::Null
        },
        "courses": courses,
        "students": students,
    }))
}

#[derive(Deserialize)]
pub struct Filtres {
    class_id: Uuid,
    period_id: Uuid,
    /// Limite la réponse à un élève ; son rang reste celui de la classe.
    student_id: Option<Uuid>,
}

/// Périmètre d'une classe : inconnue de l'acteur, elle n'existe pas pour lui.
async fn perimetre_de_classe(
    op: &mut Operation<'_>,
    permission: &str,
    classe: Uuid,
) -> Result<Perimetre, Echec> {
    let perimetre = op.perimetre(permission).await?;
    if perimetre.couvre_classe(classe) {
        Ok(perimetre)
    } else {
        Err(classe_introuvable())
    }
}

/// `GET /assessment/results?class_id=&period_id=`.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.read").await?;
    let perimetre = perimetre_de_classe(&mut op, "grade.read", filtres.class_id).await?;
    let dossier = Dossier::charger(
        &mut op,
        filtres.class_id,
        filtres.period_id,
        None,
        Comptees::Publiees,
    )
    .await?;
    let vue = Vue::nouvelle(&perimetre, dossier.classe.id, &dossier.cours);
    let corps = matrice(
        &mut op,
        &dossier,
        filtres.period_id,
        &vue,
        filtres.student_id,
    )
    .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Deserialize)]
pub struct DemandeCalcul {
    class_id: Uuid,
    period_id: Uuid,
}

/// `POST /assessment/results/compute` : recalcule la classe à partir des notes
/// publiées. Rejouable : les mêmes notes donnent les mêmes résultats.
pub async fn calculer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(demande): Corps<DemandeCalcul>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.update").await?;
    let perimetre = perimetre_de_classe(&mut op, "grade.update", demande.class_id).await?;
    reserver(&mut op, demande.class_id).await?;
    let dossier = Dossier::charger(
        &mut op,
        demande.class_id,
        demande.period_id,
        None,
        Comptees::Publiees,
    )
    .await?;
    let vue = Vue::nouvelle(&perimetre, dossier.classe.id, &dossier.cours);
    if !vue.complete {
        return Err(Echec::interdit(
            "Le calcul des résultats est réservé au titulaire de la classe et à la direction.",
        )
        .into());
    }
    let periode = dossier
        .periode(demande.period_id)
        .ok_or_else(|| ErreurApi::introuvable("Période introuvable."))?;
    if dossier.classe.year_status != "active" || periode.status == "locked" {
        return Err(ErreurApi::regle(
            PERIODE_VERROUILLEE,
            "Cette période est verrouillée : ses résultats ne peuvent plus être recalculés.",
        ));
    }
    if dossier.baremes.is_empty() {
        return Err(ErreurApi::regle(
            "SCHEME_MISSING",
            "Aucun barème n'est configuré pour cette classe. Définissez-le dans Configuration, Notation.",
        ));
    }
    let etendue = dossier.etendue(demande.period_id);
    // Un élève arrivé d'une autre classe peut avoir des notes publiées alors que
    // sa nouvelle classe n'a encore rien publié.
    let rien_de_publie = !dossier
        .calcul
        .evaluations
        .iter()
        .any(|evaluation| etendue.contient(evaluation.periode))
        && !dossier
            .calcul
            .notes
            .iter()
            .any(|note| etendue.contient(note.epreuve.periode));
    if rien_de_publie {
        return Err(ErreurApi::regle(
            "NO_PUBLISHED_MARKS",
            "Aucune évaluation n'est publiée pour cette période : il n'y a rien à calculer.",
        ));
    }
    let lignes = dossier.recalculer(&mut op).await?;
    let corps = matrice(&mut op, &dossier, demande.period_id, &vue, None).await?;
    op.auditer(
        "result.computed",
        "class",
        Some(dossier.classe.id),
        None,
        Some(&json!({
            "class": dossier.classe.display_name,
            "period": periode.name,
            "periods": dossier.periodes.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            "students": dossier.eleves.len(),
            "results": lignes,
            "missing_marks": corps["missing_marks"],
        })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
