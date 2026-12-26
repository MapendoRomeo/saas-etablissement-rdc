//! Qui peut lire et écrire les notes d'un cours, et quand.
//!
//! Lire suit le périmètre du socle (`Perimetre::cours`) : un titulaire voit les
//! notes de toute sa classe. Écrire est plus étroit : un enseignant n'écrit que
//! dans les cours qu'il tient ce jour-là, les siens ou ceux où il remplace
//! (FR-NOT-003, FR-TCH-008, BR-TCH-04).

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use socle::attributions_roles::charger_attributions_effectives;
use socle::perimetre::{cours_remplaces, service};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::erreurs::{Echec, NOTE_PUBLIEE, PERIODE_VERROUILLEE};

/// Rôles système dont le périmètre dépend de la personne, pas d'une portée.
const ROLES_PERSONNELS: [&str; 3] = ["ENSEIGNANT", "PARENT", "ELEVE"];

/// Permissions que le rôle Enseignant accorde sur les cours affectés. Publier
/// n'en fait pas partie : ce droit vient d'un autre rôle, avec sa propre portée.
const PERMISSIONS_ENSEIGNANT: [&str; 4] =
    ["exam.create", "exam.update", "grade.create", "grade.update"];

/// Cours où l'acteur peut écrire avec une permission donnée.
#[derive(Debug, Default)]
pub struct CoursModifiables {
    complet: bool,
    /// Classes couvertes par la portée d'un rôle de direction.
    classes: HashSet<Uuid>,
    /// Cours que l'enseignant tient aujourd'hui.
    cours: HashSet<Uuid>,
    /// Ses cours que quelqu'un d'autre assure en ce moment, pour le dire au refus.
    remplaces: HashSet<Uuid>,
}

impl CoursModifiables {
    pub fn couvre(&self, cours: Uuid, classe: Uuid) -> bool {
        self.complet || self.classes.contains(&classe) || self.cours.contains(&cours)
    }

    /// Pourquoi un cours qui se lit ne s'écrit pas : quelqu'un le remplace, ou il n'est
    /// pas à lui.
    pub fn refus(&self, cours: Uuid) -> Echec {
        Echec::interdit(if self.remplaces.contains(&cours) {
            "Quelqu'un vous remplace en ce moment : vous pouvez consulter ce cours, pas le \
             modifier."
        } else {
            "Ce cours ne vous est pas affecté : vous pouvez le consulter, pas le modifier."
        })
    }

    /// La même règle pour une requête : tout, sinon ces classes et ces cours.
    pub fn bornes(&self) -> (bool, Vec<Uuid>, Vec<Uuid>) {
        let liste = |ids: &HashSet<Uuid>| ids.iter().copied().collect();
        (self.complet, liste(&self.classes), liste(&self.cours))
    }

    pub async fn charger(op: &mut Operation<'_>, permission: &str) -> Result<Self, ErreurApi> {
        if !op.peut(permission) {
            return Ok(Self::default());
        }
        let perimetre = op.perimetre(permission).await?;
        if perimetre.complet {
            return Ok(Self {
                complet: true,
                ..Self::default()
            });
        }
        let (tenant, utilisateur) = (op.acteur.tenant_id(), op.acteur.user_id());
        let remplaces = cours_remplaces(op, tenant, utilisateur).await?;
        let remplaces = remplaces.into_iter().collect();
        if perimetre.cours.is_empty() {
            return Ok(Self {
                remplaces,
                ..Self::default()
            });
        }
        let membre = op.acteur.session.membership_id;
        let attributions = charger_attributions_effectives(op, tenant, membre).await?;
        let (mut enseigne, mut portees) = (false, Vec::new());
        for attribution in attributions {
            if !attribution
                .permissions
                .iter()
                .any(|code| code == permission)
            {
                continue;
            }
            match attribution.role_systeme.as_deref() {
                Some("ENSEIGNANT") => enseigne = true,
                Some(role) if ROLES_PERSONNELS.contains(&role) => {}
                _ => portees.extend(attribution.portees),
            }
        }
        let cours = if enseigne {
            let mut tenus = service(op, tenant, utilisateur, None).await?.cours;
            tenus.retain(|cours| perimetre.cours.contains(cours));
            tenus
        } else {
            Vec::new()
        };
        let classes = if portees.is_empty() {
            Vec::new()
        } else {
            let cibles = |voulu: &str| -> Vec<Uuid> {
                portees
                    .iter()
                    .filter(|portee| portee.scope_type.as_str() == voulu)
                    .filter_map(|portee| portee.scope_id)
                    .collect()
            };
            sqlx::query_scalar(
                "SELECT c.id
                 FROM classes c
                 JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
                 JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
                 WHERE c.tenant_id = $1
                   AND (c.campus_id = ANY($2) OR y.education_level_id = ANY($3)
                        OR c.grade_id = ANY($4) OR c.section_id = ANY($5) OR c.id = ANY($6))",
            )
            .bind(tenant)
            .bind(cibles("campus"))
            .bind(cibles("education_level"))
            .bind(cibles("grade"))
            .bind(cibles("section"))
            .bind(cibles("class"))
            .fetch_all(&mut **op)
            .await?
        };
        Ok(Self {
            complet: false,
            classes: classes.into_iter().collect(),
            cours: cours.into_iter().collect(),
            remplaces,
        })
    }
}

/// Évaluation, avec tout ce qui décide de l'écriture de ses notes.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EvaluationCiblee {
    pub id: Uuid,
    pub title: String,
    pub class_subject_id: Uuid,
    pub class_id: Uuid,
    pub class_name: String,
    pub subject_name: String,
    pub period_id: Uuid,
    pub parent_period_id: Option<Uuid>,
    pub category_id: Uuid,
    pub kind: String,
    pub evaluation_date: NaiveDate,
    pub max_score: Decimal,
    pub weight: Decimal,
    pub status: String,
    pub version: i64,
    pub year_status: String,
    pub period_status: String,
    pub parent_status: Option<String>,
    pub grading_open_at: Option<DateTime<Utc>>,
    pub grading_close_at: Option<DateTime<Utc>>,
    pub maintenant: DateTime<Utc>,
    /// Les familles ne la voient pas, ou plus ; elle compte quand même.
    pub hidden_at: Option<DateTime<Utc>>,
    /// Des bulletins publiés de la classe s'appuient sur ses notes.
    pub published_cards: bool,
    /// L'acteur tient ce cours aujourd'hui : le sien, ou celui où il remplace.
    pub affecte: bool,
}

/// Bulletins publiés de la classe `cs.class_id` qui portent les notes de la période
/// `p` : les siens, ceux de son semestre et ceux de l'année.
macro_rules! bulletins_de_la_periode {
    () => {
        "FROM report_cards b
         WHERE b.tenant_id = p.tenant_id AND b.class_id = cs.class_id AND b.status = 'published'
           AND (b.period_id IN (p.id, p.parent_period_id)
                OR (b.period_id IS NULL AND b.academic_year_id = p.academic_year_id))"
    };
}
pub(crate) use bulletins_de_la_periode;

macro_rules! sql_evaluation {
    ($suite:literal) => {
        concat!(
            "SELECT e.id, e.title, e.class_subject_id, cs.class_id, c.display_name AS class_name,
                    m.name AS subject_name, e.period_id, p.parent_period_id,
                    e.category_id, k.kind, e.evaluation_date, e.max_score, e.weight, e.status,
                    e.version, y.status AS year_status, p.status AS period_status,
                    parente.status AS parent_status, p.grading_open_at, p.grading_close_at,
                    now() AS maintenant, e.hidden_at,
                    EXISTS (SELECT 1 ",
            bulletins_de_la_periode!(),
            ") AS published_cards,
                    cs.active AND EXISTS (
                        SELECT 1
                        FROM tenant_courant() ecole
                        CROSS JOIN LATERAL (
                            SELECT (now() AT TIME ZONE ecole.timezone)::date AS jour) auj
                        JOIN persons pe ON pe.tenant_id = e.tenant_id AND pe.user_id = $3
                        JOIN teachers t ON t.tenant_id = pe.tenant_id AND t.person_id = pe.id
                             AND t.status = 'active'
                        JOIN membership_role_assignments a
                          ON a.tenant_id = e.tenant_id AND a.membership_id = $4
                             AND a.role_kind = 'system' AND a.role_code = 'ENSEIGNANT'
                        -- Le remplaçant du jour passe avant l'enseignant affecté.
                        WHERE t.id = coalesce(
                            (SELECT r.substitute_id FROM remplacements_en_vigueur($1, auj.jour) r
                              WHERE r.class_subject_id = e.class_subject_id),
                            (SELECT ta.teacher_id FROM cours_affectes($1, auj.jour) ta
                              WHERE ta.class_subject_id = e.class_subject_id))) AS affecte
             FROM evaluations e
             JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
             JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             JOIN evaluation_categories k ON k.tenant_id = e.tenant_id AND k.id = e.category_id
             JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
             JOIN academic_periods p ON p.tenant_id = e.tenant_id AND p.id = e.period_id
             LEFT JOIN academic_periods parente
               ON parente.tenant_id = p.tenant_id AND parente.id = p.parent_period_id
             WHERE e.tenant_id = $1 AND e.id = $2 ",
            $suite
        )
    };
}

/// Ce que l'appelant va faire de l'évaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    Lecture,
    /// Écrire des notes : interdit une publication simultanée.
    SaisieDeNotes,
    /// Modifier ou publier l'évaluation : attend la fin des saisies en cours.
    Modification,
}

impl EvaluationCiblee {
    pub fn publiee(&self) -> bool {
        self.status == "published"
    }

    pub async fn charger(op: &mut Operation<'_>, id: Uuid, usage: Usage) -> Result<Self, Echec> {
        let sql = match usage {
            Usage::Lecture => sql_evaluation!(""),
            Usage::SaisieDeNotes => sql_evaluation!("FOR SHARE OF e"),
            Usage::Modification => sql_evaluation!("FOR UPDATE OF e"),
        };
        sqlx::query_as(sql)
            .bind(op.acteur.tenant_id())
            .bind(id)
            .bind(op.acteur.user_id())
            .bind(op.acteur.session.membership_id)
            .fetch_optional(&mut **op)
            .await?
            .ok_or_else(evaluation_introuvable)
    }

    /// Exige un accès en lecture au cours : hors périmètre, l'évaluation
    /// n'existe pas pour l'acteur.
    pub async fn exiger_lecture(
        &self,
        op: &mut Operation<'_>,
        permission: &str,
    ) -> Result<(), Echec> {
        if op
            .perimetre(permission)
            .await?
            .couvre_cours(self.class_subject_id)
        {
            Ok(())
        } else {
            Err(evaluation_introuvable())
        }
    }

    /// Exige le droit d'écrire dans ce cours avec `permission`.
    pub async fn exiger_ecriture(
        &self,
        op: &mut Operation<'_>,
        permission: &str,
    ) -> Result<(), Echec> {
        if !op.peut(permission) {
            return Err(permission_refusee());
        }
        // Cas courant et répété à la synchronisation : aucune autre requête.
        if self.affecte && PERMISSIONS_ENSEIGNANT.contains(&permission) {
            return Ok(());
        }
        let cours = (self.class_subject_id, self.class_id);
        exiger_cours_modifiable(op, permission, cours, evaluation_introuvable).await
    }

    pub fn fenetre(&self) -> Fenetre<'_> {
        Fenetre {
            year_status: &self.year_status,
            period_status: &self.period_status,
            parent_status: self.parent_status.as_deref(),
            ouverture: self.grading_open_at,
            fermeture: self.grading_close_at,
            maintenant: self.maintenant,
            bulletins_publies: self.published_cards,
        }
    }

    /// Notes modifiables en saisie directe.
    pub fn exiger_modifiable(&self) -> Result<(), Echec> {
        if self.publiee() {
            return Err(Echec::conflit(
                NOTE_PUBLIEE,
                "Les notes de cette évaluation sont publiées : corrigez une note avec un motif.",
            ));
        }
        self.fenetre().saisie_ouverte()
    }
}

/// Fenêtre de saisie : année active, période ouverte, dates respectées
/// (BR-NOT-03).
pub struct Fenetre<'a> {
    pub year_status: &'a str,
    pub period_status: &'a str,
    pub parent_status: Option<&'a str>,
    pub ouverture: Option<DateTime<Utc>>,
    pub fermeture: Option<DateTime<Utc>>,
    pub maintenant: DateTime<Utc>,
    /// Pour le dire à qui trouve la période fermée.
    pub bulletins_publies: bool,
}

impl Fenetre<'_> {
    /// La période accepte-t-elle encore des évaluations ?
    pub fn periode_ouverte(&self) -> Result<(), Echec> {
        let refus = if self.year_status != "active" {
            "L'année scolaire n'est pas active : les notes ne peuvent pas être modifiées."
        } else if self.parent_status == Some("locked") || self.period_status == "locked" {
            if self.bulletins_publies {
                "Cette période est verrouillée et ses bulletins sont publiés."
            } else {
                "Cette période est verrouillée. La direction peut la déverrouiller."
            }
        } else if self.period_status == "planned" {
            "Cette période n'est pas encore ouverte."
        } else if self.period_status != "open" {
            if self.bulletins_publies {
                "Cette période est clôturée et ses bulletins sont publiés."
            } else {
                "Cette période est clôturée. La direction peut la rouvrir."
            }
        } else if self.fermeture.is_some_and(|fin| self.maintenant > fin) {
            "La saisie des notes de cette période est fermée."
        } else {
            return Ok(());
        };
        Err(Echec::regle(PERIODE_VERROUILLEE, refus))
    }

    pub fn saisie_ouverte(&self) -> Result<(), Echec> {
        self.periode_ouverte()?;
        if self.ouverture.is_some_and(|debut| self.maintenant < debut) {
            return Err(Echec::regle(
                PERIODE_VERROUILLEE,
                "La saisie des notes de cette période n'est pas encore ouverte.",
            ));
        }
        Ok(())
    }
}

/// Exige le droit d'écrire dans un cours (et sa classe) avec `permission`. Hors du
/// périmètre, il est `introuvable` ; lisible sans être tenu, comme celui d'un enseignant
/// pendant qu'on le remplace, c'est un refus qui le dit.
pub async fn exiger_cours_modifiable(
    op: &mut Operation<'_>,
    permission: &str,
    (cours, classe): (Uuid, Uuid),
    introuvable: fn() -> Echec,
) -> Result<(), Echec> {
    let modifiables = CoursModifiables::charger(op, permission).await?;
    if modifiables.couvre(cours, classe) {
        return Ok(());
    }
    let lisible = op.perimetre(permission).await?.couvre_cours(cours)
        || op.perimetre("exam.read").await?.couvre_cours(cours);
    Err(if lisible {
        modifiables.refus(cours)
    } else {
        introuvable()
    })
}

pub fn evaluation_introuvable() -> Echec {
    Echec::introuvable("Évaluation introuvable.")
}

pub fn cours_introuvable() -> Echec {
    Echec::introuvable("Cours introuvable.")
}

/// Refus métier (et non panne) : la synchronisation doit pouvoir le rapporter.
fn permission_refusee() -> Echec {
    Echec::interdit("Vous n'avez pas la permission requise pour cette action.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    fn fenetre(annee: &'static str, periode: &'static str) -> Fenetre<'static> {
        Fenetre {
            year_status: annee,
            period_status: periode,
            parent_status: Some("open"),
            ouverture: None,
            fermeture: None,
            maintenant: Utc::now(),
            bulletins_publies: false,
        }
    }

    fn code(resultat: Result<(), Echec>) -> Option<String> {
        resultat
            .err()
            .map(|echec| echec.refus().expect("refus métier").0)
    }

    #[test]
    fn la_saisie_exige_une_annee_active_et_une_periode_ouverte() {
        assert!(fenetre("active", "open").saisie_ouverte().is_ok());
        for (annee, periode) in [
            ("closed", "open"),
            ("active", "planned"),
            ("active", "closed"),
            ("active", "locked"),
        ] {
            assert_eq!(
                code(fenetre(annee, periode).saisie_ouverte()).as_deref(),
                Some(PERIODE_VERROUILLEE),
                "{annee}/{periode}"
            );
        }
        let mut semestre_verrouille = fenetre("active", "open");
        semestre_verrouille.parent_status = Some("locked");
        assert!(semestre_verrouille.saisie_ouverte().is_err());
    }

    #[test]
    fn une_periode_fermee_ne_parle_de_bulletins_publies_que_s_il_y_en_a() {
        for statut in ["closed", "locked"] {
            for publies in [true, false] {
                let mut fermee = fenetre("active", statut);
                fermee.bulletins_publies = publies;
                let refus = fermee.saisie_ouverte().unwrap_err();
                let (_, message) = refus.refus().expect("refus métier");
                assert_eq!(
                    message.contains("bulletins sont publiés"),
                    publies,
                    "{message}"
                );
            }
        }
    }

    #[test]
    fn la_fenetre_de_saisie_borne_les_dates() {
        let mut pas_encore = fenetre("active", "open");
        pas_encore.ouverture = Some(pas_encore.maintenant + TimeDelta::hours(1));
        assert!(pas_encore.saisie_ouverte().is_err());
        assert!(
            pas_encore.periode_ouverte().is_ok(),
            "une évaluation se prépare avant l'ouverture de la saisie"
        );
        let mut terminee = fenetre("active", "open");
        terminee.fermeture = Some(terminee.maintenant - TimeDelta::hours(1));
        assert!(terminee.saisie_ouverte().is_err());
        assert!(terminee.periode_ouverte().is_err());
    }
}
