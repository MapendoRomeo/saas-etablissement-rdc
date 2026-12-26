//! Périmètre de données d'une permission (DM-INV-022, FR-IAM-005).
//!
//! Une permission dit *quoi* ; le périmètre dit *sur qui*. Il dépend du rôle
//! qui accorde la permission :
//! - PARENT : ses enfants, si le lien est actif et vérifié ;
//! - ELEVE : lui-même ;
//! - ENSEIGNANT : ses cours affectés et les classes dont il est titulaire, aux
//!   dates de ses affectations. Un remplaçant les tient à sa place pendant le
//!   remplacement ; la personne remplacée en garde alors la seule lecture ;
//! - autre rôle : tout l'établissement, ou les classes de sa portée.
//!
//! Un même compte peut cumuler plusieurs rôles : les périmètres s'ajoutent.
//! Tout module qui lit ou écrit des données d'élèves DOIT filtrer avec ce
//! périmètre ; la permission seule ne suffit jamais.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use iam::portee::TypePortee;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::attributions_roles::{AttributionEffective, charger_attributions_effectives};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Perimetre {
    /// Tout l'établissement ; les listes sont alors sans objet.
    pub complet: bool,
    /// Classes visibles en entier (titulaire, portée d'un rôle).
    pub classes: Vec<Uuid>,
    /// Classes où l'acteur enseigne au moins un cours : liste des élèves,
    /// appel et emploi du temps, mais pas les notes des autres cours.
    pub classes_enseignees: Vec<Uuid>,
    /// Cours de classe (`class_subjects`) dont les notes sont accessibles.
    pub cours: Vec<Uuid>,
    /// Élèves accessibles individuellement (enfants, soi-même).
    pub eleves: Vec<Uuid>,
}

impl Perimetre {
    pub fn tout() -> Self {
        Self {
            complet: true,
            ..Self::default()
        }
    }

    /// `true` si aucune donnée n'est accessible.
    pub fn est_vide(&self) -> bool {
        !self.complet
            && self.classes.is_empty()
            && self.classes_enseignees.is_empty()
            && self.cours.is_empty()
            && self.eleves.is_empty()
    }

    /// Classes dont l'acteur peut voir les élèves et faire l'appel.
    pub fn classes_visibles(&self) -> Vec<Uuid> {
        let mut classes: BTreeSet<Uuid> = self.classes.iter().copied().collect();
        classes.extend(&self.classes_enseignees);
        classes.into_iter().collect()
    }

    pub fn couvre_classe(&self, classe: Uuid) -> bool {
        self.complet || self.classes.contains(&classe) || self.classes_enseignees.contains(&classe)
    }

    pub fn couvre_cours(&self, cours: Uuid) -> bool {
        self.complet || self.cours.contains(&cours)
    }

    /// Un élève est couvert s'il est lié à l'acteur ou inscrit (inscription
    /// active) dans une classe visible.
    pub async fn couvre_eleve(
        &self,
        conn: &mut PgConnection,
        tenant_id: Uuid,
        eleve: Uuid,
    ) -> Result<bool, sqlx::Error> {
        if self.complet || self.eleves.contains(&eleve) {
            return Ok(true);
        }
        let classes = self.classes_visibles();
        if classes.is_empty() {
            return Ok(false);
        }
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM enrollments
              WHERE tenant_id = $1 AND student_id = $2 AND status = 'active'
                AND class_id = ANY($3))",
        )
        .bind(tenant_id)
        .bind(eleve)
        .bind(&classes)
        .fetch_one(&mut *conn)
        .await
    }
}

/// Vrai si ce rôle vaut pour tout l'établissement : ni rôle de relation
/// (parent, élève, enseignant), ni portée limitée à certaines classes.
fn vaut_partout(attribution: &AttributionEffective) -> bool {
    !matches!(
        attribution.role_systeme.as_deref(),
        Some("PARENT" | "ELEVE" | "ENSEIGNANT")
    ) && (attribution.portees.is_empty()
        || attribution.portees.iter().any(|portee| {
            // « Toutes les classes », « tous les campus »… ou l'école, unique
            // par établissement.
            portee.scope_id.is_none() || portee.scope_type == TypePortee::School
        }))
}

/// Permissions tenues seulement d'un rôle limité : l'API les refuse pour une
/// donnée commune à tout l'établissement. Les clients masquent ces écrans.
pub async fn permissions_limitees(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    membership_id: Uuid,
) -> Result<BTreeSet<String>, sqlx::Error> {
    let attributions = charger_attributions_effectives(conn, tenant_id, membership_id).await?;
    let (entieres, limitees): (Vec<_>, Vec<_>) = attributions.iter().partition(|a| vaut_partout(a));
    let codes = |roles: Vec<&AttributionEffective>| -> BTreeSet<String> {
        roles
            .iter()
            .flat_map(|role| role.permissions.iter().cloned())
            .collect()
    };
    let entieres = codes(entieres);
    Ok(codes(limitees).difference(&entieres).cloned().collect())
}

/// Profil enseignant d'un compte, un jour donné. C'est le seul endroit du code où
/// se lit ce qu'il tient ce jour-là : ses affectations, sans celles où quelqu'un le
/// remplace, et celles où il remplace quelqu'un.
struct Profil {
    tenant_id: Uuid,
    id: Uuid,
    jour: NaiveDate,
}

impl Profil {
    async fn charger(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        user_id: Uuid,
        jour: Option<NaiveDate>,
    ) -> Result<Option<Self>, sqlx::Error> {
        let profil: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT t.id, coalesce($3, (now() AT TIME ZONE ecole.timezone)::date)
             FROM persons p
             JOIN teachers t ON t.tenant_id = p.tenant_id AND t.person_id = p.id
             CROSS JOIN tenant_courant() ecole
             WHERE p.tenant_id = $1 AND p.user_id = $2 AND t.status = 'active'",
        )
        .bind(tenant_id)
        .bind(user_id)
        .bind(jour)
        .fetch_optional(conn)
        .await?;
        Ok(profil.map(|(id, jour)| Self {
            tenant_id,
            id,
            jour,
        }))
    }

    /// Cours tenus, avec leur classe. `lecture` ajoute ceux où il est remplacé.
    async fn cours(
        &self,
        conn: &mut PgConnection,
        lecture: bool,
    ) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
        sqlx::query_as(
            "SELECT cs.id, cs.class_id
             FROM (SELECT a.class_subject_id FROM cours_affectes($1, $3) a
                    WHERE a.teacher_id = $2
                      AND ($4 OR NOT EXISTS (
                           SELECT 1 FROM remplacements_en_vigueur($1, $3) r
                            WHERE r.class_subject_id = a.class_subject_id))
                   UNION
                   SELECT r.class_subject_id FROM remplacements_en_vigueur($1, $3) r
                    WHERE r.substitute_id = $2) tenus
             JOIN class_subjects cs
               ON cs.tenant_id = $1 AND cs.id = tenus.class_subject_id AND cs.active",
        )
        .bind(self.tenant_id)
        .bind(self.id)
        .bind(self.jour)
        .bind(lecture)
        .fetch_all(conn)
        .await
    }

    /// Classes dont il est titulaire, ou dont il remplace le titulaire.
    async fn classes(
        &self,
        conn: &mut PgConnection,
        lecture: bool,
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT a.class_id FROM classes_affectees($1, $3) a
              WHERE a.teacher_id = $2
                AND ($4 OR NOT EXISTS (
                     SELECT 1 FROM remplacements_en_vigueur($1, $3) r
                      WHERE r.class_id = a.class_id AND r.class_subject_id IS NULL))
             UNION
             SELECT r.class_id FROM remplacements_en_vigueur($1, $3) r
              WHERE r.substitute_id = $2 AND r.class_subject_id IS NULL",
        )
        .bind(self.tenant_id)
        .bind(self.id)
        .bind(self.jour)
        .bind(lecture)
        .fetch_all(conn)
        .await
    }
}

/// Ce qu'un compte enseigne un jour donné, en propre ou comme remplaçant, sans ce
/// qu'il ne couvre qu'à un autre titre (les cours de la classe dont il est titulaire,
/// la direction).
#[derive(Debug, Default)]
pub struct Service {
    pub cours: Vec<Uuid>,
    /// Classes dont il tient lieu de titulaire.
    pub classes: Vec<Uuid>,
}

/// Service d'aujourd'hui, ou du `jour` demandé.
pub async fn service(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    jour: Option<NaiveDate>,
) -> Result<Service, sqlx::Error> {
    let Some(profil) = Profil::charger(&mut *conn, tenant_id, user_id, jour).await? else {
        return Ok(Service::default());
    };
    let cours = profil.cours(&mut *conn, false).await?;
    Ok(Service {
        cours: cours.into_iter().map(|(cours, _)| cours).collect(),
        classes: profil.classes(conn, false).await?,
    })
}

/// Cours où quelqu'un tient la place de ce compte aujourd'hui. Il les lit encore : un
/// refus d'y écrire lui dit qu'on le remplace, et non que le cours n'est pas à lui.
pub async fn cours_remplaces(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let Some(profil) = Profil::charger(&mut *conn, tenant_id, user_id, None).await? else {
        return Ok(Vec::new());
    };
    sqlx::query_scalar(
        "SELECT r.class_subject_id FROM remplacements_en_vigueur($1, $3) r
         WHERE r.replaced_id = $2 AND r.class_subject_id IS NOT NULL",
    )
    .bind(profil.tenant_id)
    .bind(profil.id)
    .bind(profil.jour)
    .fetch_all(conn)
    .await
}

/// Calcule le périmètre accordé par `permission` ; vide si l'acteur ne la
/// détient pas. Les dates d'affectation et de remplacement se comparent au jour du
/// serveur, dans le fuseau de l'établissement.
pub async fn charger(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    permission: &str,
) -> Result<Perimetre, sqlx::Error> {
    charger_au(conn, tenant_id, user_id, permission, None).await
}

/// Périmètre tel qu'il est un jour donné : pour écrire sur ce jour-là, il faut
/// aussi y avoir tenu la classe ou le cours.
pub async fn charger_au(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    permission: &str,
    jour: Option<NaiveDate>,
) -> Result<Perimetre, sqlx::Error> {
    let appartenance: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, is_owner FROM tenant_memberships
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((membership_id, proprietaire)) = appartenance else {
        return Ok(Perimetre::default());
    };
    if proprietaire {
        return Ok(Perimetre::tout());
    }

    let (mut parent, mut eleve, mut enseignant) = (false, false, false);
    let mut cibles: Vec<(TypePortee, Uuid)> = Vec::new();
    for attribution in charger_attributions_effectives(conn, tenant_id, membership_id).await? {
        if !attribution
            .permissions
            .iter()
            .any(|code| code == permission)
        {
            continue;
        }
        if vaut_partout(&attribution) {
            return Ok(Perimetre::tout());
        }
        match attribution.role_systeme.as_deref() {
            Some("PARENT") => parent = true,
            Some("ELEVE") => eleve = true,
            Some("ENSEIGNANT") => enseignant = true,
            _ => cibles.extend(
                attribution
                    .portees
                    .into_iter()
                    .filter_map(|portee| portee.scope_id.map(|cible| (portee.scope_type, cible))),
            ),
        }
    }

    let mut eleves: BTreeSet<Uuid> = BTreeSet::new();
    let mut classes: BTreeSet<Uuid> = BTreeSet::new();
    let mut classes_enseignees: BTreeSet<Uuid> = BTreeSet::new();
    let mut cours: BTreeSet<Uuid> = BTreeSet::new();

    if parent {
        eleves.extend(
            sqlx::query_scalar::<_, Uuid>(
                "SELECT gs.student_id
                 FROM persons p
                 JOIN guardians g ON g.tenant_id = p.tenant_id AND g.person_id = p.id
                 JOIN guardian_students gs
                   ON gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                 JOIN students s ON s.tenant_id = gs.tenant_id AND s.id = gs.student_id
                 WHERE p.tenant_id = $1 AND p.user_id = $2 AND g.status = 'active'
                   AND gs.status = 'active' AND gs.verified_at IS NOT NULL
                   AND s.status <> 'archived'",
            )
            .bind(tenant_id)
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?,
        );
    }
    if eleve {
        eleves.extend(
            sqlx::query_scalar::<_, Uuid>(
                "SELECT s.id FROM persons p
                 JOIN students s ON s.tenant_id = p.tenant_id AND s.person_id = p.id
                 WHERE p.tenant_id = $1 AND p.user_id = $2 AND s.status <> 'archived'",
            )
            .bind(tenant_id)
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?,
        );
    }
    if enseignant {
        // Remplacé, un enseignant garde la lecture et rien d'autre.
        let lecture = permission.ends_with(".read");
        if let Some(profil) = Profil::charger(&mut *conn, tenant_id, user_id, jour).await? {
            for (cours_id, classe_id) in profil.cours(&mut *conn, lecture).await? {
                cours.insert(cours_id);
                classes_enseignees.insert(classe_id);
            }
            classes.extend(profil.classes(&mut *conn, lecture).await?);
        }
    }
    if !cibles.is_empty() {
        let de_type = |voulu: TypePortee| -> Vec<Uuid> {
            cibles
                .iter()
                .filter(|(type_portee, _)| *type_portee == voulu)
                .map(|(_, cible)| *cible)
                .collect()
        };
        classes.extend(
            sqlx::query_scalar::<_, Uuid>(
                "SELECT c.id
                 FROM classes c
                 JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
                 JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
                 WHERE c.tenant_id = $1
                   AND (c.campus_id = ANY($2) OR y.education_level_id = ANY($3)
                        OR c.grade_id = ANY($4) OR c.section_id = ANY($5) OR c.id = ANY($6))",
            )
            .bind(tenant_id)
            .bind(de_type(TypePortee::Campus))
            .bind(de_type(TypePortee::EducationLevel))
            .bind(de_type(TypePortee::Grade))
            .bind(de_type(TypePortee::Section))
            .bind(de_type(TypePortee::Class))
            .fetch_all(&mut *conn)
            .await?,
        );
    }
    if !classes.is_empty() {
        let classes: Vec<Uuid> = classes.iter().copied().collect();
        cours.extend(
            sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM class_subjects WHERE tenant_id = $1 AND class_id = ANY($2)",
            )
            .bind(tenant_id)
            .bind(&classes)
            .fetch_all(&mut *conn)
            .await?,
        );
    }

    Ok(Perimetre {
        complet: false,
        classes: classes.into_iter().collect(),
        classes_enseignees: classes_enseignees.into_iter().collect(),
        cours: cours.into_iter().collect(),
        eleves: eleves.into_iter().collect(),
    })
}
