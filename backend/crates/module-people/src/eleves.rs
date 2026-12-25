//! Dossier de l'élève : recherche, création avec tuteurs et inscription,
//! correction, archivage (US-07-01, US-07-04, US-07-06).

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use kernel::texte::nom_affiche;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Perimetre, Resultat, page};
use sqlx::FromRow;
use uuid::Uuid;

use crate::classes::verrouiller_classe;
use crate::commun::{
    Controle, Identifiant, Identite, IdentiteSaisie, classe_ref, ecart, eleve_ref, motif_contenu,
    motifs_recherche,
};
use crate::{inscriptions, tuteurs};

const STATUTS: [&str; 3] = ["active", "inactive", "archived"];

/// Exige que l'élève existe et soit dans le périmètre accordé par la
/// permission ; sinon `404`, sans distinguer les deux cas.
pub async fn exiger_visible(
    op: &mut Operation<'_>,
    permission: &str,
    eleve: Uuid,
) -> Result<Perimetre, ErreurApi> {
    let perimetre = op.perimetre(permission).await?;
    let tenant = op.acteur.tenant_id();
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM students WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(tenant)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?;
    if existe && perimetre.couvre_eleve(&mut *op, tenant, eleve).await? {
        Ok(perimetre)
    } else {
        Err(ErreurApi::introuvable("Élève introuvable."))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filtres {
    q: Option<String>,
    class_id: Option<String>,
    status: Option<String>,
    year_id: Option<String>,
    /// `true` : inscrits dans l'année ; `false` : sans classe.
    enrolled: Option<String>,
}

#[derive(FromRow)]
struct LigneEleve {
    id: Uuid,
    matricule: String,
    status: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    gender: Option<String>,
    birth_date: Option<NaiveDate>,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    enrollment_id: Option<Uuid>,
    class_id: Option<Uuid>,
    class_name: Option<String>,
}

impl LigneEleve {
    fn json(&self) -> Value {
        let mut ligne = eleve_ref(
            self.id,
            &self.matricule,
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        );
        ligne["gender"] = json!(self.gender);
        ligne["birth_date"] = json!(self.birth_date);
        ligne["status"] = json!(self.status);
        ligne["class"] = classe_ref(self.class_id, self.class_name.as_deref());
        ligne["enrollment_id"] = json!(self.enrollment_id);
        ligne["category"] = categorie(self.category_id, self.category_name.as_deref());
        ligne
    }
}

fn categorie(id: Option<Uuid>, nom: Option<&str>) -> Value {
    id.map_or(Value::Null, |id| json!({ "id": id, "name": nom }))
}

/// Filtre commun au décompte et à la page.
macro_rules! depuis_eleves {
    () => {
        " FROM students s
          JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
          LEFT JOIN student_categories k ON k.tenant_id = s.tenant_id AND k.id = s.category_id
          LEFT JOIN enrollments e ON e.tenant_id = s.tenant_id AND e.student_id = s.id
               AND e.status = 'active' AND e.academic_year_id = $2
          LEFT JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
          WHERE s.tenant_id = $1
            AND CASE WHEN $3::text IS NULL THEN s.status <> 'archived' ELSE s.status = $3 END
            AND ($4::uuid IS NULL OR e.class_id = $4)
            AND ($5::boolean IS NULL OR (e.id IS NOT NULL) = $5)
            AND (p.search_name LIKE ALL($6::text[]) OR lower(s.matricule) LIKE $7::text)
            AND ($8 OR s.id = ANY($9) OR EXISTS (
                 SELECT 1 FROM enrollments v
                 WHERE v.tenant_id = s.tenant_id AND v.student_id = s.id
                   AND v.status = 'active' AND v.class_id = ANY($10)))"
    };
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.read").await?;
    let perimetre = op.perimetre("student.read").await?;
    let mut controle = Controle::default();
    let classe = controle.uuid("class_id", filtres.class_id.as_deref());
    let annee = controle.uuid("year_id", filtres.year_id.as_deref());
    let statut = controle.choix("status", filtres.status.as_deref(), &STATUTS);
    let inscrit = controle
        .choix("enrolled", filtres.enrolled.as_deref(), &["true", "false"])
        .map(|valeur| valeur == "true");
    controle.terminer()?;

    // Sans année active, l'annuaire reste consultable : la classe est vide.
    let annee = match (annee, classe) {
        (Some(annee), _) => Some(annee),
        (None, Some(classe)) => {
            sqlx::query_scalar(
                "SELECT academic_year_id FROM classes WHERE tenant_id = $1 AND id = $2",
            )
            .bind(acteur.tenant_id())
            .bind(classe)
            .fetch_optional(&mut *op)
            .await?
        }
        (None, None) => inscriptions::annee_active(&mut op).await?,
    };
    let recherche = filtres
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let motifs = motifs_recherche(recherche);
    let matricule = recherche.map(|q| motif_contenu(&q.to_lowercase()));
    let classes = perimetre.classes_visibles();

    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(annee)
                .bind(&statut)
                .bind(classe)
                .bind(inscrit)
                .bind(&motifs)
                .bind(&matricule)
                .bind(perimetre.complet)
                .bind(&perimetre.eleves)
                .bind(&classes)
        };
    }
    let total: i64 = lier!(sqlx::query_scalar(concat!(
        "SELECT count(*)",
        depuis_eleves!()
    )))
    .fetch_one(&mut *op)
    .await?;
    let lignes: Vec<LigneEleve> = lier!(sqlx::query_as(concat!(
        "SELECT s.id, s.matricule, s.status, p.last_name, p.middle_name, p.first_name, p.gender,
                p.birth_date, k.id AS category_id, k.name AS category_name,
                e.id AS enrollment_id, c.id AS class_id, c.display_name AS class_name",
        depuis_eleves!(),
        " ORDER BY p.search_name, s.matricule LIMIT $11 OFFSET $12"
    )))
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = lignes.iter().map(LigneEleve::json).collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

#[derive(FromRow)]
struct Dossier {
    person_id: Uuid,
    matricule: String,
    permit_number: Option<String>,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    status: String,
    admission_date: NaiveDate,
    notes: Option<String>,
    archived_at: Option<DateTime<Utc>>,
    archive_reason: Option<String>,
    version: i64,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    gender: Option<String>,
    birth_date: Option<NaiveDate>,
    birth_place: Option<String>,
    nationality: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    account_email: Option<String>,
    invited_email: Option<String>,
    invitation_expires_at: Option<DateTime<Utc>>,
}

impl Dossier {
    /// Verrouille la fiche avant une écriture, puis la lit.
    async fn verrouiller(op: &mut Operation<'_>, eleve: Uuid) -> Result<Self, ErreurApi> {
        sqlx::query("SELECT 1 FROM students WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
            .bind(op.acteur.tenant_id())
            .bind(eleve)
            .execute(&mut **op)
            .await?;
        Self::charger(op, eleve).await
    }

    async fn charger(op: &mut Operation<'_>, eleve: Uuid) -> Result<Self, ErreurApi> {
        sqlx::query_as(concat!(
            "SELECT s.person_id, s.matricule, s.permit_number, s.category_id,
                    k.name AS category_name, s.status, s.admission_date, s.notes, s.archived_at,
                    s.archive_reason, s.version, p.last_name, p.middle_name, p.first_name,
                    p.gender, p.birth_date, p.birth_place, p.nationality, p.phone, p.email,
                    p.address, compte.email AS account_email, i.email AS invited_email,
                    i.expires_at AS invitation_expires_at
             FROM students s
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             LEFT JOIN student_categories k
                    ON k.tenant_id = s.tenant_id AND k.id = s.category_id",
            tuteurs::compte_de_la_personne!(),
            " WHERE s.tenant_id = $1 AND s.id = $2"
        ))
        .bind(op.acteur.tenant_id())
        .bind(eleve)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Élève introuvable."))
    }

    fn affiche(&self) -> String {
        nom_affiche(
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        )
    }

    /// État comparable pour l'audit d'une correction.
    fn audit(&self) -> Value {
        json!({
            "last_name": self.last_name, "middle_name": self.middle_name,
            "first_name": self.first_name, "gender": self.gender, "birth_date": self.birth_date,
            "birth_place": self.birth_place, "nationality": self.nationality,
            "phone": self.phone, "email": self.email, "address": self.address,
            "matricule": self.matricule, "permit_number": self.permit_number,
            "category_id": self.category_id, "admission_date": self.admission_date,
            "notes": self.notes,
        })
    }
}

/// La permission vaut-elle pour cet élève ? Diriger une classe n'ouvre pas les
/// dossiers d'une autre, où l'on ne fait qu'enseigner.
async fn peut_pour(
    op: &mut Operation<'_>,
    permission: &str,
    eleve: Uuid,
) -> Result<bool, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let perimetre = op.perimetre(permission).await?;
    Ok(perimetre.couvre_eleve(op, tenant, eleve).await?)
}

/// Fiche complète selon les droits de l'acteur : les tuteurs exigent
/// `parent.read`, les observations internes et l'état du compte
/// `student.update`, et seules les personnes ayant accès à tout
/// l'établissement lisent les motifs de départ.
pub async fn fiche(
    op: &mut Operation<'_>,
    eleve: Uuid,
    perimetre: &Perimetre,
) -> Result<Value, ErreurApi> {
    let dossier = Dossier::charger(op, eleve).await?;
    let mut inscriptions = inscriptions::historique(op, eleve, perimetre.complet).await?;
    let en_cours = inscriptions::en_cours(&inscriptions);
    if !peut_pour(op, "enrollment.read", eleve).await? {
        inscriptions.retain(|inscription| inscription["status"] == "active");
    }
    let tuteurs_visibles = peut_pour(op, "parent.read", eleve).await?;
    let tuteurs = if tuteurs_visibles {
        tuteurs::liens_de_l_eleve(op, eleve).await?
    } else {
        Vec::new()
    };
    let mut corps = eleve_ref(
        eleve,
        &dossier.matricule,
        &dossier.last_name,
        dossier.middle_name.as_deref(),
        &dossier.first_name,
    );
    let interne = peut_pour(op, "student.update", eleve).await?;
    let complement = json!({
        "person_id": dossier.person_id,
        "gender": dossier.gender,
        "birth_date": dossier.birth_date,
        "birth_place": dossier.birth_place,
        "nationality": dossier.nationality,
        "phone": dossier.phone,
        "email": dossier.email,
        "address": dossier.address,
        "permit_number": dossier.permit_number,
        "category": categorie(dossier.category_id, dossier.category_name.as_deref()),
        "admission_date": dossier.admission_date,
        "notes": interne.then_some(dossier.notes),
        "account": interne.then(|| tuteurs::compte_json(
            dossier.account_email.as_deref(),
            dossier.invited_email.as_deref(),
            dossier.invitation_expires_at,
        )),
        "status": dossier.status,
        "archived_at": dossier.archived_at,
        "archive_reason": dossier.archive_reason,
        "version": dossier.version,
        "current_enrollment": en_cours,
        "enrollments": inscriptions,
        "guardians": tuteurs,
        "guardians_visible": tuteurs_visibles,
    });
    if let (Some(cible), Value::Object(champs)) = (corps.as_object_mut(), complement) {
        cible.extend(champs);
    }
    Ok(corps)
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.read").await?;
    let perimetre = exiger_visible(&mut op, "student.read", id).await?;
    let corps = fiche(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct EleveSaisie {
    #[serde(flatten)]
    identite: IdentiteSaisie,
    matricule: Option<String>,
    permit_number: Option<String>,
    category_id: Option<String>,
    admission_date: Option<String>,
    notes: Option<String>,
    // Création seulement.
    guardians: Vec<tuteurs::LienSaisie>,
    class_id: Option<String>,
    enrollment_date: Option<String>,
    confirm_duplicate: bool,
    confirm_capacity: bool,
    // Modification seulement.
    version: Option<i64>,
}

struct EleveControle {
    identite: Identite,
    matricule: Option<String>,
    permis: Option<String>,
    categorie: Option<Uuid>,
    admission: NaiveDate,
    notes: Option<String>,
}

impl EleveSaisie {
    fn controler(&self, controle: &mut Controle) -> EleveControle {
        let identite = Identite::controler(controle, &self.identite, "de l'élève");
        if identite.genre.is_none() {
            exiger_renseigne(
                controle,
                "gender",
                self.identite.gender.as_deref(),
                "Indiquez le sexe de l'élève.",
            );
        }
        if identite.naissance.is_none() {
            exiger_renseigne(
                controle,
                "birth_date",
                self.identite.birth_date.as_deref(),
                "Indiquez la date de naissance.",
            );
        }
        let matricule = controle.texte("matricule", self.matricule.as_deref(), 40);
        if matricule.as_deref().is_some_and(|m| {
            !m.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-/._".contains(c))
        }) {
            controle.signaler("matricule", "Lettres, chiffres et - / . _ uniquement.");
        }
        EleveControle {
            identite,
            matricule,
            permis: controle.texte("permit_number", self.permit_number.as_deref(), 40),
            categorie: controle.uuid("category_id", self.category_id.as_deref()),
            admission: controle.date_passee("admission_date", self.admission_date.as_deref()),
            notes: controle.texte("notes", self.notes.as_deref(), 2_000),
        }
    }
}

/// Signale un champ obligatoire vide ; une valeur invalide l'est déjà.
fn exiger_renseigne(controle: &mut Controle, champ: &str, valeur: Option<&str>, message: &str) {
    if valeur.is_none_or(|texte| texte.trim().is_empty()) {
        controle.signaler(champ, message);
    }
}

const MATRICULE_PRIS: &[(&str, &str, &str)] = &[
    (
        "students_matricule_unique",
        "MATRICULE_TAKEN",
        "Ce matricule est déjà attribué à un autre élève.",
    ),
    (
        "students_category_fk",
        "CATEGORY_NOT_FOUND",
        "Cette catégorie n'existe pas.",
    ),
];

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<EleveSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.create").await?;
    let perimetre = op.perimetre("student.create").await?;
    let mut controle = Controle::default();
    let eleve = saisie.controler(&mut controle);
    let liens = tuteurs::controler_liste(&mut controle, &saisie.guardians);
    let classe = controle.uuid("class_id", saisie.class_id.as_deref());
    let entree = controle.date_passee("enrollment_date", saisie.enrollment_date.as_deref());
    if !perimetre.complet && classe.is_none() {
        // Sans classe, l'élève échapperait aussitôt au périmètre de l'auteur.
        controle.signaler(
            "class_id",
            "Choisissez une classe dont vous avez la charge.",
        );
    }
    controle.terminer()?;

    signaler_doublons(
        &mut op,
        &eleve.identite,
        &liens,
        &perimetre,
        saisie.confirm_duplicate,
    )
    .await?;
    let classe = match classe {
        Some(classe) => {
            op.exiger("enrollment.create")?;
            let perimetre = op.perimetre("enrollment.create").await?;
            let classe = verrouiller_classe(&mut op, classe, &perimetre).await?;
            classe
                .controler_places(&mut op, 1, saisie.confirm_capacity)
                .await?;
            Some(classe)
        }
        None => None,
    };

    let personne = eleve.identite.inserer(&mut op).await?;
    let matricule = match &eleve.matricule {
        Some(matricule) => matricule.clone(),
        None => matricule_suivant(&mut op, eleve.admission.year()).await?,
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO students
             (id, tenant_id, person_id, matricule, permit_number, category_id, admission_date, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(personne)
    .bind(&matricule)
    .bind(&eleve.permis)
    .bind(eleve.categorie)
    .bind(eleve.admission)
    .bind(&eleve.notes)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, MATRICULE_PRIS))?;
    let mut apres = eleve.identite.en_json();
    apres["matricule"] = json!(matricule);
    apres["possible_duplicate_confirmed"] = json!(saisie.confirm_duplicate);
    op.auditer("student.created", "student", Some(id), None, Some(&apres))
        .await?;
    for lien in &liens {
        tuteurs::rattacher(&mut op, "student.create", id, lien).await?;
    }
    if let Some(classe) = classe {
        inscriptions::inscrire(&mut op, id, &classe, entree).await?;
    }
    let corps = fiche(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Matricule de la séquence ; saute ceux déjà saisis à la main.
async fn matricule_suivant(op: &mut Operation<'_>, annee: i32) -> Result<String, ErreurApi> {
    loop {
        let matricule = op.numero("student", annee).await?;
        let pris: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM students WHERE tenant_id = $1 AND matricule = $2)",
        )
        .bind(op.acteur.tenant_id())
        .bind(&matricule)
        .fetch_one(&mut **op)
        .await?;
        if !pris {
            return Ok(matricule);
        }
    }
}

/// Même nom (quel que soit l'ordre des mots) et même date de naissance :
/// `409 POSSIBLE_DUPLICATE` avec les fiches trouvées, sauf confirmation.
async fn signaler_doublons(
    op: &mut Operation<'_>,
    identite: &Identite,
    liens: &[tuteurs::Lien],
    perimetre: &Perimetre,
    confirme: bool,
) -> Result<(), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let mots = identite.mots();
    // Deux envois simultanés de la même fiche passent l'un après l'autre.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "eleve:{tenant}:{}:{}",
            identite.naissance.unwrap_or_default(),
            mots.join(" ")
        ))
        .execute(&mut **op)
        .await?;
    if confirme {
        return Ok(());
    }
    let lignes: Vec<LigneEleve> = sqlx::query_as(
        "SELECT s.id, s.matricule, s.status, p.last_name, p.middle_name, p.first_name, p.gender,
                p.birth_date, NULL::uuid AS category_id, NULL::text AS category_name,
                e.id AS enrollment_id, c.id AS class_id, c.display_name AS class_name
         FROM persons p
         JOIN students s ON s.tenant_id = p.tenant_id AND s.person_id = p.id
         LEFT JOIN academic_years y ON y.tenant_id = s.tenant_id AND y.status = 'active'
         LEFT JOIN enrollments e ON e.tenant_id = s.tenant_id AND e.student_id = s.id
              AND e.status = 'active' AND e.academic_year_id = y.id
         LEFT JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         WHERE p.tenant_id = $1 AND p.birth_date = $2
           AND (SELECT array_agg(mot ORDER BY mot COLLATE \"C\")
                FROM regexp_split_to_table(p.search_name, ' ') AS mot) = $3::text[]
         ORDER BY s.created_at LIMIT 5",
    )
    .bind(tenant)
    .bind(identite.naissance)
    .bind(&mots)
    .fetch_all(&mut **op)
    .await?;
    let mut doublons = Vec::new();
    let mut hors_perimetre = 0;
    for ligne in &lignes {
        if perimetre.couvre_eleve(&mut *op, tenant, ligne.id).await? {
            doublons.push(ligne.json());
        } else {
            hors_perimetre += 1;
        }
    }
    let tuteurs = tuteurs::doublons(op, liens, perimetre).await?;
    if lignes.is_empty() && tuteurs.is_empty() {
        return Ok(());
    }
    let message = if lignes.is_empty() {
        "Un tuteur portant ce nom est déjà enregistré. Réutilisez sa fiche, ou confirmez qu'il s'agit d'une autre personne."
    } else {
        "Un élève portant ce nom et né le même jour est déjà enregistré. Vérifiez avant de créer une seconde fiche."
    };
    Err(
        ErreurApi::conflit("POSSIBLE_DUPLICATE", message).avec_donnees(json!({
            "duplicates": doublons,
            "outside_scope_count": hors_perimetre,
            "guardian_duplicates": tuteurs,
        })),
    )
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<EleveSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    let perimetre = exiger_visible(&mut op, "student.update", id).await?;
    let mut controle = Controle::default();
    let eleve = saisie.controler(&mut controle);
    if eleve.matricule.is_none() {
        exiger_renseigne(
            &mut controle,
            "matricule",
            saisie.matricule.as_deref(),
            "Le matricule est obligatoire.",
        );
    }
    controle.terminer()?;
    let ancien = Dossier::verrouiller(&mut op, id).await?;
    if saisie.version != Some(ancien.version) {
        return Err(ErreurApi::version_perimee());
    }
    exiger_non_archive(&ancien.status)?;
    sqlx::query(
        "UPDATE students
         SET matricule = $3, permit_number = $4, category_id = $5, admission_date = $6, notes = $7,
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&eleve.matricule)
    .bind(&eleve.permis)
    .bind(eleve.categorie)
    .bind(eleve.admission)
    .bind(&eleve.notes)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, MATRICULE_PRIS))?;
    eleve.identite.modifier(&mut op, ancien.person_id).await?;
    let nouveau = Dossier::charger(&mut op, id).await?;
    if let Some((avant, apres)) = ecart(&ancien.audit(), &nouveau.audit()) {
        op.auditer(
            "student.updated",
            "student",
            Some(id),
            Some(&avant),
            Some(&apres),
        )
        .await?;
    }
    let corps = fiche(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub fn exiger_non_archive(statut: &str) -> Result<(), ErreurApi> {
    if statut == "archived" {
        Err(ErreurApi::conflit(
            "STUDENT_ARCHIVED",
            "Cet élève est archivé. Restaurez sa fiche avant de la modifier.",
        ))
    } else {
        Ok(())
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ArchivageSaisie {
    reason: Option<String>,
}

/// L'archivage retire l'élève des listes et coupe l'accès de ses tuteurs et
/// de son compte (périmètre), sans rien effacer.
pub async fn archiver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<ArchivageSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.archive").await?;
    let perimetre = exiger_visible(&mut op, "student.archive", id).await?;
    let mut controle = Controle::default();
    let motif = controle.requis(
        "reason",
        saisie.reason.as_deref(),
        500,
        "Indiquez le motif de l'archivage.",
    );
    controle.terminer()?;
    let dossier = Dossier::verrouiller(&mut op, id).await?;
    if dossier.status == "archived" {
        return Err(ErreurApi::conflit(
            "STUDENT_ALREADY_ARCHIVED",
            "Cet élève est déjà archivé.",
        ));
    }
    if inscriptions::a_une_inscription_active(&mut op, id).await? {
        return Err(ErreurApi::conflit(
            "ACTIVE_ENROLLMENT",
            "Cet élève a une inscription en cours. Enregistrez d'abord son transfert, son retrait ou la fin de l'inscription.",
        ));
    }
    sqlx::query(
        "UPDATE students
         SET status = 'archived', archived_at = now(), archive_reason = $3, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&motif)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "student.archived",
        "student",
        Some(id),
        Some(&json!({ "status": dossier.status })),
        Some(&json!({
            "status": "archived", "reason": motif, "matricule": dossier.matricule,
            "display_name": dossier.affiche(),
        })),
    )
    .await?;
    let corps = fiche(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub async fn restaurer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.restore").await?;
    let perimetre = exiger_visible(&mut op, "student.restore", id).await?;
    let dossier = Dossier::verrouiller(&mut op, id).await?;
    if dossier.status != "archived" {
        return Err(ErreurApi::conflit(
            "STUDENT_NOT_ARCHIVED",
            "Cet élève n'est pas archivé.",
        ));
    }
    sqlx::query(
        "UPDATE students
         SET status = 'active', archived_at = NULL, archive_reason = NULL, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "student.restored",
        "student",
        Some(id),
        Some(&json!({ "status": "archived", "reason": dossier.archive_reason })),
        Some(&json!({ "status": "active" })),
    )
    .await?;
    let corps = fiche(&mut op, id, &perimetre).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub async fn lister_categories(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.read").await?;
    let categories = categories(&mut op).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": categories })).into_response())
}

async fn categories(op: &mut Operation<'_>) -> Result<Vec<Value>, ErreurApi> {
    let lignes: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT id, code, name, active FROM student_categories WHERE tenant_id = $1 ORDER BY name",
    )
    .bind(op.acteur.tenant_id())
    .fetch_all(&mut **op)
    .await?;
    Ok(lignes
        .iter()
        .map(|(id, code, nom, active)| {
            json!({ "id": id, "code": code, "name": nom, "active": active })
        })
        .collect())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CategorieSaisie {
    code: Option<String>,
    name: Option<String>,
}

pub async fn creer_categorie(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<CategorieSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.update").await?;
    // Les catégories sont communes à l'école. Pas `ouvrir_etablissement` : le site
    // en déduirait qu'un rôle limité ne modifie aucun élève (`PERMISSIONS_COMMUNES`).
    if !op.perimetre("student.update").await?.complet {
        return Err(ErreurApi::interdit());
    }
    let mut controle = Controle::default();
    let nom = controle.requis(
        "name",
        saisie.name.as_deref(),
        80,
        "Indiquez le nom de la catégorie.",
    );
    let code = controle.requis(
        "code",
        saisie.code.as_deref(),
        20,
        "Indiquez un code court.",
    );
    controle.terminer()?;
    let (id, code) = (Uuid::now_v7(), code.to_uppercase());
    sqlx::query(
        "INSERT INTO student_categories (id, tenant_id, code, name) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&code)
    .bind(&nom)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "student_categories_code_unique",
                "CATEGORY_EXISTS",
                "Une catégorie porte déjà ce code.",
            )],
        )
    })?;
    op.valider().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": id, "code": code, "name": nom, "active": true })),
    )
        .into_response())
}
