//! Du dossier de la classe aux instantanés de bulletin, sans base de données.
//! Déterministe : mêmes données, mêmes bulletins.

use std::collections::HashMap;

use rust_decimal::Decimal;
use uuid::Uuid;

use crate::calcul::{
    Statistiques, Total, canonique, classer, statistiques, synthese_annuelle, totaliser,
};
use crate::dossier::{Dossier, Eleve, Periode, TotalCategorie};
use crate::instantane::{
    Annuel, Bloc, Case, Classe, Colonne, Decision, Ecole, Genre, Instantane, Ligne, Orientation,
    Reference, Regles, Resultat, ResultatCours, SCHEMA, Semestre, Signature,
};
use crate::modele::FORMAT;

/// Bulletin composé, à numéroter et dater avant écriture. `None` : l'élève n'a
/// aucune note exploitable, il n'a pas de bulletin.
#[derive(Debug)]
pub struct Bulletin {
    pub eleve: Eleve,
    pub contenu: Option<Instantane>,
}

/// Ordre des colonnes : travaux journaliers, examen, repêchage.
fn ordre(kind: &str) -> u8 {
    match kind {
        "continuous" => 0,
        "exam" => 1,
        _ => 2,
    }
}

pub fn composer(dossier: &Dossier) -> Vec<Bulletin> {
    let colonnes: HashMap<Uuid, Vec<Colonne>> = dossier
        .blocs
        .iter()
        .map(|bloc| (bloc.id, colonnes_du_bloc(dossier, bloc)))
        .collect();
    let blocs: Vec<Vec<Bloc>> = dossier
        .eleves
        .iter()
        .map(|eleve| {
            dossier
                .blocs
                .iter()
                .map(|periode| composer_bloc(dossier, eleve, periode, &colonnes[&periode.id]))
                .collect()
        })
        .collect();
    let generaux: Vec<Option<Total>> = blocs
        .iter()
        .map(|blocs| {
            let totaux: Vec<Option<Total>> = blocs.iter().map(|bloc| bloc.total.clone()).collect();
            match dossier.genre {
                Genre::Annual => synthese_annuelle(dossier.modele.regle_annuelle, &totaux),
                _ => totaux.into_iter().next().flatten(),
            }
        })
        .collect();
    let candidats: Vec<_> = generaux
        .iter()
        .zip(&dossier.eleves)
        .map(|(total, eleve)| (total.as_ref().map(|total| total.percentage), eleve.cle()))
        .collect();
    let rangs = classer(&candidats);
    let pourcentages: Vec<Decimal> = candidats.iter().filter_map(|(valeur, _)| *valeur).collect();
    let classe = Ensemble {
        effectif: entier(dossier.eleves.len()),
        classes: entier(pourcentages.len()),
        statistiques: statistiques(&pourcentages),
        modele: dossier.modele.empreinte(),
    };

    dossier
        .eleves
        .iter()
        .zip(blocs)
        .zip(generaux.into_iter().zip(rangs))
        .map(|((eleve, blocs), (general, rang))| Bulletin {
            eleve: eleve.clone(),
            contenu: general.map(|total| assembler(dossier, eleve, blocs, &total, rang, &classe)),
        })
        .collect()
}

struct Ensemble {
    effectif: i32,
    classes: i32,
    statistiques: Option<Statistiques>,
    /// Empreinte du modèle, la même pour toute la classe.
    modele: String,
}

fn entier(nombre: usize) -> i32 {
    i32::try_from(nombre).unwrap_or(i32::MAX)
}

/// Colonnes communes à la classe, hors repêchage : un élève sans aucune note
/// garde les mêmes colonnes que les autres.
fn colonnes_du_bloc(dossier: &Dossier, bloc: &Periode) -> Vec<Colonne> {
    let mut categories: Vec<&TotalCategorie> = Vec::new();
    for resultat in dossier
        .resultats
        .values()
        .filter(|r| r.period_id == bloc.id)
    {
        for categorie in resultat
            .category_totals
            .iter()
            .filter(|c| c.kind != "remedial")
        {
            let connue = categories.iter().any(|c| {
                (c.category_id, c.period_id) == (categorie.category_id, categorie.period_id)
            });
            if !connue {
                categories.push(categorie);
            }
        }
    }
    let mut colonnes = nommer(dossier, &categories);
    colonnes.sort_by_cached_key(|colonne| cle_de_colonne(dossier, colonne));
    colonnes
}

fn cle_de_colonne(dossier: &Dossier, colonne: &Colonne) -> (u8, usize, String, Uuid) {
    let rang = colonne
        .period_id
        .and_then(|periode| dossier.elementaires.iter().position(|id| *id == periode))
        .unwrap_or(usize::MAX);
    (
        ordre(&colonne.kind),
        rang,
        colonne.category.clone(),
        colonne.category_id,
    )
}

/// Intitulés du format : `TJ1`, `TJ2`, `Examen`. Quand l'école distingue
/// plusieurs catégories de travaux, son code remplace « TJ ».
fn nommer(dossier: &Dossier, categories: &[&TotalCategorie]) -> Vec<Colonne> {
    let distinctes = |kind: &str| {
        let mut ids: Vec<Uuid> = categories
            .iter()
            .filter(|c| c.kind == kind)
            .map(|c| c.category_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    };
    let (travaux, examens) = (distinctes("continuous"), distinctes("exam"));
    categories
        .iter()
        .map(|categorie| {
            let numero = categorie
                .period_id
                .and_then(|periode| dossier.elementaires.iter().position(|id| *id == periode))
                .map_or_else(String::new, |rang| (rang + 1).to_string());
            let label = match categorie.kind.as_str() {
                "continuous" if travaux <= 1 => format!("TJ{numero}"),
                "exam" if examens <= 1 => "Examen".to_owned(),
                "remedial" => "Repêch.".to_owned(),
                _ => format!("{} {numero}", categorie.code).trim().to_owned(),
            };
            Colonne {
                kind: categorie.kind.clone(),
                label,
                category_id: categorie.category_id,
                category: categorie.name.clone(),
                period_id: categorie.period_id,
            }
        })
        .collect()
}

fn composer_bloc(
    dossier: &Dossier,
    eleve: &Eleve,
    periode: &Periode,
    communes: &[Colonne],
) -> Bloc {
    let resultats: Vec<_> = dossier
        .cours
        .iter()
        .map(|cours| dossier.resultat(eleve.enrollment_id, periode.id, cours.id))
        .collect();
    // DM-INV-046 : le repêchage ne se voit que chez l'élève qui l'a passé.
    let mut repechages: Vec<&TotalCategorie> = Vec::new();
    for categorie in resultats
        .iter()
        .flatten()
        .flat_map(|r| r.category_totals.iter())
    {
        if categorie.kind == "remedial"
            && categorie.score.is_some()
            && !repechages
                .iter()
                .any(|c| c.category_id == categorie.category_id)
        {
            repechages.push(categorie);
        }
    }
    let mut columns = communes.to_vec();
    columns.extend(nommer(dossier, &repechages));

    let subjects: Vec<Ligne> = dossier
        .cours
        .iter()
        .zip(&resultats)
        .map(|(cours, resultat)| Ligne {
            class_subject_id: cours.id,
            name: cours.name.clone(),
            is_optional: cours.is_optional,
            // Coefficient réellement appliqué aux notes.
            coefficient: canonique(resultat.map_or(cours.coefficient, |r| r.coefficient)),
            cells: columns
                .iter()
                .map(|colonne| {
                    let categorie = (*resultat)?.category_totals.iter().find(|c| {
                        (c.category_id, c.period_id) == (colonne.category_id, colonne.period_id)
                    })?;
                    Some(Case {
                        score: categorie.score.map(canonique),
                        max: canonique(categorie.max_score),
                        counted: categorie.counted,
                        missing: categorie.missing,
                    })
                })
                .collect(),
            result: resultat.map(|r| ResultatCours {
                total: canonique(r.total),
                max: canonique(r.max_total),
                percentage: canonique(r.percentage),
                weighted_points: canonique(r.weighted_points),
                weighted_max: canonique(r.weighted_max),
                rank: r.rank,
                appreciation: dossier.appreciation(r.percentage),
            }),
            missing_marks: resultat
                .map_or(0, |r| u32::try_from(r.missing_marks).unwrap_or_default()),
        })
        .collect();
    Bloc {
        period: Reference {
            id: periode.id,
            name: periode.name.clone(),
        },
        total: totaliser(
            subjects
                .iter()
                .filter_map(|ligne| ligne.result.as_ref())
                .map(|r| (r.weighted_points, r.weighted_max)),
        ),
        columns,
        subjects,
    }
}

/// Pourcentage de chaque cours sur l'ensemble des blocs : la décision annuelle
/// regarde le cours sur l'année, pas semestre par semestre.
fn pourcentages_par_cours(blocs: &[Bloc], nombre: usize) -> Vec<Decimal> {
    (0..nombre)
        .filter_map(|rang| {
            totaliser(
                blocs
                    .iter()
                    .filter_map(|bloc| bloc.subjects[rang].result.as_ref())
                    .map(|r| (r.weighted_points, r.weighted_max)),
            )
            .map(|total| total.percentage)
        })
        .collect()
}

/// Côte à côte, chaque partie de l'année prend 25,5 mm de totaux et au moins 9 mm par
/// colonne (`pdf::tableau_annuel`). Au-delà de 210 mm, le nom des cours n'a plus de
/// place : en portrait, chaque partie garde son tableau.
fn tient_en_paysage(blocs: &[Bloc]) -> bool {
    let colonnes: usize = blocs.iter().map(|bloc| bloc.columns.len()).sum();
    25.5 * blocs.len() as f64 + 9.0 * colonnes as f64 <= 210.0
}

fn assembler(
    dossier: &Dossier,
    eleve: &Eleve,
    blocs: Vec<Bloc>,
    total: &Total,
    rang: Option<i32>,
    classe: &Ensemble,
) -> Instantane {
    let reglages = &dossier.modele.reglages;
    let par_cours = pourcentages_par_cours(&blocs, dossier.cours.len());
    let lignes = || blocs.iter().flat_map(|bloc| &bloc.subjects);
    // Le règlement de l'école peut réserver la décision à la fin d'année, et
    // rendre le rang facultatif (BR-NOT-09) : masqués, ils ne sont pas écrits.
    let affichee = dossier.genre == Genre::Annual || reglages.show_interim_decision;
    let decision = dossier.decision.as_ref().filter(|_| affichee).map(|regle| {
        let outcome = regle.decider(total.percentage, &par_cours);
        Decision {
            outcome,
            label: regle.libelle(outcome).to_owned(),
            failed_subjects: u32::try_from(regle.echecs(&par_cours)).unwrap_or(u32::MAX),
            rule: regle.clone(),
        }
    });
    let ecole = &dossier.etablissement;
    let titulaire = dossier.classe.titulaire();
    // Une signature enregistrée porte le nom et le titre de qui a signé, jamais
    // ceux du modèle de bulletin.
    let direction = match ecole.signature_image_id {
        Some(image) => Signature {
            title: ecole.signatory_title.clone().unwrap_or_default(),
            name: ecole.signatory_name.clone(),
            image_id: Some(image),
            dated: true,
        },
        None => Signature {
            title: reglages.head_title.clone(),
            name: reglages.head_name.clone(),
            image_id: None,
            dated: true,
        },
    };
    let mut signatures = vec![
        Signature {
            title: "Le Titulaire".to_owned(),
            name: titulaire.clone(),
            image_id: None,
            dated: true,
        },
        direction,
    ];
    if reglages.parent_signature {
        signatures.push(Signature {
            title: "Le Parent ou Tuteur".to_owned(),
            name: None,
            image_id: None,
            dated: true,
        });
    }
    signatures.push(Signature {
        title: "Sceau de l'établissement".to_owned(),
        name: None,
        image_id: None,
        dated: false,
    });

    let c = &dossier.classe;
    Instantane {
        schema: SCHEMA,
        format_code: FORMAT.to_owned(),
        template_version: dossier.modele.version_format,
        template_checksum: Some(classe.modele.clone()),
        orientation: (dossier.genre == Genre::Annual
            && reglages.annual_landscape
            && tient_en_paysage(&blocs))
        .then_some(Orientation::Landscape),
        student_photo: reglages.student_photo,
        conformity_status: dossier.modele.conformite.clone(),
        genre: dossier.genre,
        number: String::new(),
        revision: 1,
        amendment: None,
        ministry: reglages.ministry.clone(),
        school: Ecole {
            name: ecole
                .name
                .clone()
                .unwrap_or_else(|| ecole.nom_tenant.clone()),
            code: ecole.school_code.clone(),
            approval_number: ecole.approval_number.clone(),
            education_province: ecole.education_province.clone(),
            district: ecole.district.clone(),
            commune: ecole.commune.clone(),
            address: ecole.address.clone(),
            phone: ecole.phone.clone(),
            email: ecole.email.clone(),
            motto: ecole.motto.clone(),
            logo_image_id: ecole.logo_image_id,
        },
        year: Reference {
            id: c.academic_year_id,
            name: c.year_name.clone(),
        },
        period: dossier
            .periode
            .as_ref()
            .map(|periode| crate::instantane::Periode {
                id: periode.id,
                name: periode.name.clone(),
                start_date: periode.start_date,
                end_date: periode.end_date,
            }),
        class: Classe {
            id: c.id,
            display_name: c.display_name.clone(),
            level: c.niveau().to_owned(),
            cycle: c.cycle_name.clone(),
            grade: c.grade_name.clone(),
            section: c.section_name.clone(),
            campus: c.campus_name.clone(),
            homeroom_teacher: titulaire,
        },
        class_size: classe.effectif,
        student: crate::instantane::Eleve {
            id: eleve.student_id,
            enrollment_id: eleve.enrollment_id,
            matricule: eleve.matricule.clone(),
            permit_number: eleve.permit_number.clone(),
            display_name: eleve.nom(),
            gender: eleve.gender.clone(),
            birth_date: eleve.birth_date,
            birth_place: eleve.birth_place.clone(),
        },
        result: Resultat {
            points: total.points,
            max: total.max,
            percentage: total.percentage,
            rank: rang.filter(|_| reglages.show_rank),
            ranked_count: classe.classes,
            appreciation: dossier.appreciation(total.percentage),
            subject_count: entier(dossier.cours.len()),
            missing_marks: lignes().map(|ligne| ligne.missing_marks).sum(),
            ungraded_subjects: u32::try_from(lignes().filter(|l| l.result.is_none()).count())
                .unwrap_or(u32::MAX),
        },
        annual: (dossier.genre == Genre::Annual).then(|| Annuel {
            rule: dossier.modele.regle_annuelle,
            semesters: blocs
                .iter()
                .map(|bloc| Semestre {
                    period_id: bloc.period.id,
                    name: bloc.period.name.clone(),
                    percentage: bloc.total.as_ref().map(|total| total.percentage),
                })
                .collect(),
        }),
        blocks: blocs,
        rules: Regles::reference(reglages.show_rank),
        decision,
        statistics: classe.statistiques.clone(),
        attendance: dossier
            .assiduite
            .get(&eleve.enrollment_id)
            .copied()
            .unwrap_or_default(),
        conduct: None,
        application: None,
        signatures,
        footer_note: reglages.footer_note.clone(),
        issued_on: ecole.jour,
        generated_at: chrono::DateTime::UNIX_EPOCH,
        generated_by: String::new(),
        publication: None,
        verification_code: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_paysage_laisse_toujours_leur_place_aux_noms_des_cours() {
        let annee = |parties: usize, colonnes: usize| {
            let colonne = Colonne {
                kind: "continuous".to_owned(),
                label: "TJ".to_owned(),
                category_id: Uuid::nil(),
                category: "Travaux journaliers".to_owned(),
                period_id: None,
            };
            let bloc = Bloc {
                period: Reference {
                    id: Uuid::nil(),
                    name: "Partie".to_owned(),
                },
                columns: vec![colonne; colonnes],
                subjects: Vec::new(),
                total: None,
            };
            vec![bloc; parties]
        };
        // Deux semestres ou trois trimestres de deux périodes, avec examen et repêchage.
        assert!(tient_en_paysage(&annee(2, 4)));
        assert!(tient_en_paysage(&annee(3, 4)));
        // Six parties nommées par l'école, ou quatre de trois périodes : en portrait.
        assert!(!tient_en_paysage(&annee(6, 2)));
        assert!(!tient_en_paysage(&annee(4, 4)));
    }
}
