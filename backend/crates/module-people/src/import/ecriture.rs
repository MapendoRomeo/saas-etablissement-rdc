//! Écritures d'un import : tous les élèves confirmés, ou aucun ; et leur retrait, tant
//! qu'ils n'ont servi à rien.
//!
//! Deux mille élèves font huit mille lignes en base. Elles partent par table, en une seule
//! instruction : la confirmation tient dans le délai d'une requête, sans tâche de fond.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate};
use kernel::texte::nom_affiche;
use serde_json::{Value, json};
use socle::audit_matrice::verifier_action;
use socle::journal_audit::assainir_json;
use socle::{ErreurApi, Operation, Perimetre};
use sqlx::types::Json;
use uuid::Uuid;

use super::analyse::{Fiche, Ligne};
use crate::classes::{Classe, verrouiller_classe};

/// Ajout de plusieurs lignes d'une table, reçues en JSON sous le nom de leurs colonnes.
macro_rules! ajout {
    ($table:literal, $colonnes:literal) => {
        concat!(
            "INSERT INTO ",
            $table,
            " (tenant_id, ",
            $colonnes,
            ") SELECT $1, ",
            $colonnes,
            " FROM jsonb_populate_recordset(NULL::",
            $table,
            ", $2)"
        )
    };
}

/// Une contrainte refuse ce que l'aperçu acceptait : quelqu'un a écrit entre-temps.
const DEVANCE: &[(&str, &str, &str)] = &[(
    "students_matricule_unique",
    "IMPORT_CHANGED",
    "Un matricule de ce fichier vient d'être attribué à un autre élève. Relisez l'aperçu, puis confirmez de nouveau.",
)];

async fn ajouter(
    op: &mut Operation<'_>,
    instruction: &'static str,
    lignes: &[Value],
) -> Result<(), ErreurApi> {
    if lignes.is_empty() {
        return Ok(());
    }
    let tenant = op.acteur.tenant_id();
    sqlx::query(instruction)
        .bind(tenant)
        .bind(Json(lignes))
        .execute(&mut **op)
        .await
        .map_err(|err| ErreurApi::contrainte(err, DEVANCE))?;
    Ok(())
}

/// Numéros suivants d'une séquence de l'école, dans l'ordre.
async fn numeros(
    op: &mut Operation<'_>,
    genre: &str,
    annee: i32,
    nombre: usize,
) -> Result<Vec<String>, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT numero FROM prochains_numeros($1, $2, $3, $4) WITH ORDINALITY AS n (numero, rang)
         ORDER BY rang",
    )
    .bind(op.acteur.tenant_id())
    .bind(genre)
    .bind(annee)
    .bind(i32::try_from(nombre).unwrap_or(i32::MAX))
    .fetch_all(&mut **op)
    .await?)
}

/// Matricules suivants, sans ceux déjà pris à la main, dans l'école ou dans ce fichier.
async fn matricules(
    op: &mut Operation<'_>,
    annee: i32,
    nombre: usize,
    ecrits: &[&str],
) -> Result<Vec<String>, ErreurApi> {
    let mut libres: Vec<String> = Vec::with_capacity(nombre);
    while libres.len() < nombre {
        let mut proposes = numeros(op, "student", annee, nombre - libres.len()).await?;
        let pris: Vec<String> = sqlx::query_scalar(
            "SELECT matricule FROM students WHERE tenant_id = $1 AND matricule = ANY($2)",
        )
        .bind(op.acteur.tenant_id())
        .bind(&proposes)
        .fetch_all(&mut **op)
        .await?;
        proposes.retain(|m| !pris.contains(m) && !ecrits.contains(&m.as_str()));
        libres.append(&mut proposes);
    }
    Ok(libres)
}

/// Ouvre les classes où entrent des élèves, et refuse une classe pleine comme le ferait
/// une inscription à la main. Toujours dans le même ordre : deux imports ne se bloquent
/// pas l'un l'autre.
async fn ouvrir_classes(
    op: &mut Operation<'_>,
    fiches: &[(&Ligne, &Fiche)],
    confirme: bool,
) -> Result<HashMap<Uuid, Classe>, ErreurApi> {
    let mut entrees: BTreeMap<Uuid, usize> = BTreeMap::new();
    for classe in fiches.iter().filter_map(|(_, fiche)| fiche.classe) {
        *entrees.entry(classe).or_default() += 1;
    }
    let mut classes = HashMap::with_capacity(entrees.len());
    for (id, places) in entrees {
        let classe = verrouiller_classe(op, id, &Perimetre::tout()).await?;
        classe.controler_places(op, places, confirme).await?;
        classes.insert(id, classe);
    }
    Ok(classes)
}

/// Ce que la personne a choisi pour tout l'import, et les matricules qu'elle a écrits.
pub struct Choix<'a> {
    pub date: NaiveDate,
    pub depasser: bool,
    /// Ceux de toutes les lignes, prêtes ou non.
    pub matricules_ecrits: &'a [&'a str],
}

/// Enregistre élèves, tuteurs, liens et inscriptions, puis leur audit. L'action
/// `student_import.confirmed` est déjà au journal : les autres en reprennent l'auteur.
pub async fn enregistrer(
    op: &mut Operation<'_>,
    import: Uuid,
    fiches: &[(&Ligne, &Fiche)],
    choix: &Choix<'_>,
) -> Result<(), ErreurApi> {
    let date = choix.date;
    let classes = ouvrir_classes(op, fiches, choix.depasser).await?;
    if let Some(classe) = classes.values().find(|classe| date > classe.year_end) {
        return Err(ErreurApi::validation(vec![format!(
            "enrollment_date : La date dépasse la fin de l'année {}.",
            classe.year_name
        )]));
    }
    let sans_matricule = fiches.iter().filter(|(_, f)| f.matricule.is_none()).count();
    let mut attribues = matricules(op, date.year(), sans_matricule, choix.matricules_ecrits)
        .await?
        .into_iter();
    let inscrits = fiches.iter().filter(|(_, f)| f.classe.is_some()).count();
    let mut numeros = numeros(op, "enrollment", date.year(), inscrits)
        .await?
        .into_iter();

    let auteur = op.acteur.user_id();
    let mut lot = Lot::default();
    let mut tuteurs: HashMap<&str, Uuid> = HashMap::new();
    for (ligne, fiche) in fiches {
        let eleve = Uuid::now_v7();
        let matricule = match &fiche.matricule {
            Some(matricule) => matricule.clone(),
            None => attribues.next().unwrap_or_default(),
        };
        let personne = lot.personne(fiche.identite.en_json(), &fiche.identite.cle());
        lot.eleves.push(json!({
            "id": eleve, "person_id": personne, "matricule": matricule,
            "permit_number": fiche.permis, "category_id": fiche.categorie,
            "admission_date": date,
        }));
        let mut apres = fiche.identite.en_json();
        apres["matricule"] = json!(matricule);
        apres["possible_duplicate_confirmed"] = json!(ligne.decision.as_deref() == Some("create"));
        lot.auditer("student.created", "student", eleve, &apres)?;

        let mut crees = Vec::new();
        for (rang, tuteur) in fiche.tuteurs.iter().enumerate() {
            let connu = tuteur
                .connu
                .or_else(|| tuteurs.get(tuteur.cle.as_str()).copied());
            let id = match connu {
                Some(id) => id,
                None => {
                    let id = Uuid::now_v7();
                    let personne = lot.personne(tuteur.identite.en_json(), &tuteur.identite.cle());
                    lot.tuteurs.push(json!({
                        "id": id, "person_id": personne, "occupation": tuteur.profession,
                        "status": "active",
                    }));
                    let mut apres = tuteur.identite.en_json();
                    apres["occupation"] = json!(tuteur.profession);
                    lot.auditer("guardian.created", "guardian", id, &apres)?;
                    tuteurs.insert(&tuteur.cle, id);
                    crees.push(id);
                    id
                }
            };
            let lien = Uuid::now_v7();
            let apres = json!({
                "guardian_id": id, "student_id": eleve, "relationship_type": tuteur.relation,
                "is_primary": rang == 0, "is_legal": false,
            });
            lot.auditer("guardian.linked", "guardian_student", lien, &apres)?;
            lot.liens.push(avec_id(apres, lien));
        }
        if let Some(classe) = fiche.classe.and_then(|id| classes.get(&id)) {
            let inscription = Uuid::now_v7();
            let numero = numeros.next().unwrap_or_default();
            lot.inscriptions.push(json!({
                "id": inscription, "academic_year_id": classe.academic_year_id,
                "student_id": eleve, "class_id": classe.id, "number": numero,
                "enrollment_date": date, "created_by": auteur,
            }));
            lot.affectations.push(json!({
                "id": Uuid::now_v7(), "enrollment_id": inscription, "class_id": classe.id,
                "start_date": date, "changed_by": auteur,
            }));
            let apres = json!({
                "number": numero, "student_id": eleve, "class_id": classe.id,
                "class": classe.display_name, "academic_year": classe.year_name,
                "enrollment_date": date,
            });
            lot.auditer("enrollment.created", "enrollment", inscription, &apres)?;
        }
        lot.lignes
            .push(json!({ "id": ligne.id, "student_id": eleve, "guardian_ids": crees }));
    }
    lot.ecrire(op, import).await
}

fn avec_id(mut valeur: Value, id: Uuid) -> Value {
    valeur["id"] = json!(id);
    valeur
}

/// Lignes à écrire, par table.
#[derive(Default)]
struct Lot {
    personnes: Vec<Value>,
    eleves: Vec<Value>,
    tuteurs: Vec<Value>,
    liens: Vec<Value>,
    inscriptions: Vec<Value>,
    affectations: Vec<Value>,
    /// Lignes de l'import, avec ce qu'elles ont créé.
    lignes: Vec<Value>,
    audits: Vec<Value>,
}

impl Lot {
    fn personne(&mut self, mut identite: Value, recherche: &str) -> Uuid {
        let id = Uuid::now_v7();
        identite["search_name"] = json!(recherche);
        self.personnes.push(avec_id(identite, id));
        id
    }

    /// Même masquage et même registre d'actions que le journal du socle.
    fn auditer(
        &mut self,
        action: &str,
        genre: &str,
        ressource: Uuid,
        apres: &Value,
    ) -> Result<(), ErreurApi> {
        self.audits.push(evenement(action, genre, ressource)?);
        if let Some(evenement) = self.audits.last_mut() {
            evenement["after_data"] = assainir_json(apres);
        }
        Ok(())
    }

    async fn ecrire(self, op: &mut Operation<'_>, import: Uuid) -> Result<(), ErreurApi> {
        for (instruction, lignes) in [
            (
                ajout!(
                    "persons",
                    "id, last_name, middle_name, first_name, gender, birth_date, birth_place, nationality, phone, email, address, search_name"
                ),
                &self.personnes,
            ),
            (
                ajout!(
                    "students",
                    "id, person_id, matricule, permit_number, category_id, admission_date"
                ),
                &self.eleves,
            ),
            (
                ajout!("guardians", "id, person_id, occupation"),
                &self.tuteurs,
            ),
            (
                ajout!(
                    "guardian_students",
                    "id, guardian_id, student_id, relationship_type, is_primary, is_legal"
                ),
                &self.liens,
            ),
            (
                ajout!(
                    "enrollments",
                    "id, academic_year_id, student_id, class_id, number, enrollment_date, created_by"
                ),
                &self.inscriptions,
            ),
            (
                ajout!(
                    "enrollment_class_history",
                    "id, enrollment_id, class_id, start_date, changed_by"
                ),
                &self.affectations,
            ),
        ] {
            ajouter(op, instruction, lignes).await?;
        }
        // La fiche de l'élève fait foi : son texte n'est plus gardé ici.
        sqlx::query(
            "UPDATE student_import_rows r
             SET student_id = x.student_id, guardian_ids = x.guardian_ids, content = '{}'::jsonb,
                 version = r.version + 1
             FROM jsonb_populate_recordset(NULL::student_import_rows, $2) x
             WHERE r.tenant_id = $1 AND r.id = x.id",
        )
        .bind(op.acteur.tenant_id())
        .bind(Json(&self.lignes))
        .execute(&mut **op)
        .await?;
        journaliser(op, "student_import.confirmed", import, &self.audits).await
    }
}

fn evenement(action: &str, genre: &str, ressource: Uuid) -> Result<Value, ErreurApi> {
    verifier_action(action).map_err(|err| ErreurApi::interne(&err))?;
    Ok(json!({
        "id": Uuid::now_v7(), "action": action, "resource_type": genre, "resource_id": ressource,
    }))
}

/// Écrit au journal un événement par fiche, avec l'auteur, l'adresse et l'appareil de
/// l'événement `principal` que le socle vient d'écrire pour cet import.
async fn journaliser(
    op: &mut Operation<'_>,
    principal: &str,
    import: Uuid,
    evenements: &[Value],
) -> Result<(), ErreurApi> {
    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, resource_id, before_data,
              after_data, metadata, ip_address, device, request_id)
         SELECT x.id, m.tenant_id, m.actor_user_id, x.action, x.resource_type, x.resource_id,
                x.before_data, x.after_data, jsonb_build_object('import_id', $2),
                m.ip_address, m.device, m.request_id
         FROM (SELECT * FROM audit_events
               WHERE tenant_id = $1 AND resource_id = $2 AND action = $3
               ORDER BY created_at DESC, id DESC LIMIT 1) m
         CROSS JOIN jsonb_populate_recordset(NULL::audit_events, $4) x",
    )
    .bind(op.acteur.tenant_id())
    .bind(import)
    .bind(principal)
    .bind(Json(evenements))
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Pourquoi un import ne s'annule plus.
fn refus(raison: &str) -> ErreurApi {
    ErreurApi::conflit(
        "IMPORT_IN_USE",
        format!(
            "Cet import ne s'annule plus : {raison}. Rien n'a été retiré. Archivez les élèves en trop, un par un."
        ),
    )
}

/// Ce que dit une table qui retient un élève importé.
fn raison(table: &str) -> &'static str {
    match table {
        "invoices" | "student_credits" => "un de ses élèves a déjà une facture",
        "payments" => "un de ses élèves a déjà un paiement",
        "discounts" => "un de ses élèves a déjà une remise",
        "attendance_records" | "absence_justifications" => {
            "l'appel a déjà été fait pour ses élèves"
        }
        "marks" | "subject_results" => "ses élèves ont déjà des notes",
        "report_cards" => "un de ses élèves a déjà un bulletin",
        "student_medical_info" => "un de ses élèves a déjà une fiche médicale",
        "student_photos" => "un de ses élèves a déjà une photo",
        "enrollments" | "enrollment_class_history" => {
            "un de ses élèves a été réinscrit ou a changé de classe"
        }
        _ => "ses élèves ont déjà servi ailleurs",
    }
}

/// Retire tout ce que l'import a créé, ou rien. Une fiche modifiée, liée, inscrite ou
/// citée depuis arrête tout : la base elle-même garde les élèves qui ont servi.
pub async fn retirer(op: &mut Operation<'_>, import: Uuid) -> Result<(usize, usize), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let lignes: Vec<(Uuid, Vec<Uuid>)> = sqlx::query_as(
        "SELECT student_id, guardian_ids FROM student_import_rows
         WHERE tenant_id = $1 AND import_id = $2 AND student_id IS NOT NULL",
    )
    .bind(tenant)
    .bind(import)
    .fetch_all(&mut **op)
    .await?;
    let eleves: Vec<Uuid> = lignes.iter().map(|(eleve, _)| *eleve).collect();
    let tuteurs: Vec<Uuid> = lignes
        .into_iter()
        .flat_map(|(_, tuteurs)| tuteurs)
        .collect();
    // Verrou d'abord : une fiche en cours de modification est attendue, puis vue.
    let fiches: Vec<(Uuid, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT s.id, s.matricule, p.last_name, p.middle_name, p.first_name
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = ANY($2) ORDER BY s.id FOR UPDATE",
    )
    .bind(tenant)
    .bind(&eleves)
    .fetch_all(&mut **op)
    .await?;
    let usages: (bool, bool, bool, bool) = sqlx::query_as(
        "SELECT
           EXISTS (SELECT 1 FROM students s
                   JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
                   WHERE s.tenant_id = $1 AND s.id = ANY($2)
                     AND (s.version > 1 OR p.version > 1 OR p.user_id IS NOT NULL
                          OR p.invitation_id IS NOT NULL)),
           EXISTS (SELECT 1 FROM guardians g
                   JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
                   WHERE g.tenant_id = $1 AND g.id = ANY($3)
                     AND (g.version > 1 OR p.version > 1 OR p.user_id IS NOT NULL
                          OR p.invitation_id IS NOT NULL))
           OR EXISTS (SELECT 1 FROM guardian_students l
                      WHERE l.tenant_id = $1 AND l.guardian_id = ANY($3)
                        AND l.student_id <> ALL($2))
           -- Lien vérifié, changé, ou ajouté après l'import.
           OR EXISTS (SELECT 1 FROM guardian_students l
                      JOIN students s ON s.tenant_id = l.tenant_id AND s.id = l.student_id
                      WHERE l.tenant_id = $1 AND l.student_id = ANY($2)
                        AND (l.verified_at IS NOT NULL OR l.updated_at > l.created_at
                             OR l.created_at > s.created_at)),
           EXISTS (SELECT 1 FROM enrollments e
                   JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
                   WHERE e.tenant_id = $1 AND e.student_id = ANY($2)
                     AND (e.version > 1 OR e.created_at > s.created_at)),
           EXISTS (SELECT 1 FROM documents d
                   WHERE d.tenant_id = $1 AND d.owner_type = 'student' AND d.owner_id = ANY($2))",
    )
    .bind(tenant)
    .bind(&eleves)
    .bind(&tuteurs)
    .fetch_one(&mut **op)
    .await?;
    let motif = match usages {
        (true, ..) => Some("la fiche d'un de ses élèves a été modifiée, ou son accès ouvert"),
        (_, true, ..) => Some("un de ses tuteurs a été modifié, vérifié ou lié depuis"),
        (_, _, true, _) => Some(raison("enrollments")),
        (.., true) => Some("un de ses élèves a déjà un document"),
        _ => None,
    };
    if let Some(motif) = motif {
        return Err(refus(motif));
    }
    supprimer(op, import, &eleves, &tuteurs)
        .await
        .map_err(|err| {
            let table = err.as_database_error().and_then(|bd| bd.table());
            match (err.as_database_error().and_then(|bd| bd.code()), table) {
                (Some(code), Some(table)) if code == "23503" => refus(raison(table)),
                _ => err.into(),
            }
        })?;
    let mut evenements = Vec::with_capacity(fiches.len());
    for (id, matricule, nom, post_nom, prenom) in &fiches {
        let mut retire = evenement("student.removed", "student", *id)?;
        retire["before_data"] = json!({
            "matricule": matricule, "display_name": nom_affiche(nom, post_nom.as_deref(), prenom),
        });
        evenements.push(retire);
    }
    let compte = json!({ "students": eleves.len(), "guardians": tuteurs.len() });
    op.auditer(
        "student_import.cancelled",
        "student_import",
        Some(import),
        None,
        Some(&compte),
    )
    .await?;
    journaliser(op, "student_import.cancelled", import, &evenements).await?;
    Ok((eleves.len(), tuteurs.len()))
}

async fn supprimer(
    op: &mut Operation<'_>,
    import: Uuid,
    eleves: &[Uuid],
    tuteurs: &[Uuid],
) -> Result<(), sqlx::Error> {
    let tenant = op.acteur.tenant_id();
    let mut personnes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT person_id FROM students WHERE tenant_id = $1 AND id = ANY($2)
         UNION ALL SELECT person_id FROM guardians WHERE tenant_id = $1 AND id = ANY($3)",
    )
    .bind(tenant)
    .bind(eleves)
    .bind(tuteurs)
    .fetch_all(&mut **op)
    .await?;
    personnes.sort_unstable();
    sqlx::query("DELETE FROM student_import_rows WHERE tenant_id = $1 AND import_id = $2")
        .bind(tenant)
        .bind(import)
        .execute(&mut **op)
        .await?;
    for (instruction, ids) in [
        (
            "DELETE FROM enrollment_class_history h USING enrollments e
             WHERE h.tenant_id = $1 AND e.tenant_id = $1 AND e.id = h.enrollment_id
               AND e.student_id = ANY($2)",
            eleves,
        ),
        (
            "DELETE FROM enrollments WHERE tenant_id = $1 AND student_id = ANY($2)",
            eleves,
        ),
        (
            "DELETE FROM guardian_students WHERE tenant_id = $1 AND student_id = ANY($2)",
            eleves,
        ),
        (
            "DELETE FROM students WHERE tenant_id = $1 AND id = ANY($2)",
            eleves,
        ),
        (
            "DELETE FROM guardians WHERE tenant_id = $1 AND id = ANY($2)",
            tuteurs,
        ),
        (
            "DELETE FROM persons WHERE tenant_id = $1 AND id = ANY($2)",
            &personnes[..],
        ),
    ] {
        sqlx::query(instruction)
            .bind(tenant)
            .bind(ids)
            .execute(&mut **op)
            .await?;
    }
    Ok(())
}
