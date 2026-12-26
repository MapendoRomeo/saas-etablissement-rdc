//! Identité d'un membre du personnel (`persons`). Une personne est unique par
//! établissement et porte plusieurs profils : un enseignant peut aussi être
//! parent d'élève, sa fiche d'identité est alors partagée (DM-Q05).

use chrono::NaiveDate;
use kernel::texte::cle_recherche;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::commun::{Controle, Personne};

/// Identité telle que saisie ; validée par [`SaisieIdentite::valider`].
#[derive(Debug, Default, Deserialize)]
pub struct SaisieIdentite {
    last_name: Option<String>,
    middle_name: Option<String>,
    first_name: Option<String>,
    gender: Option<String>,
    birth_date: Option<NaiveDate>,
    birth_place: Option<String>,
    nationality: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
}

#[derive(Debug)]
pub struct Identite {
    pub last_name: String,
    pub middle_name: Option<String>,
    pub first_name: String,
    gender: Option<String>,
    pub birth_date: Option<NaiveDate>,
    birth_place: Option<String>,
    nationality: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
}

/// Téléphone, e-mail et adresse seuls : ce que la personne corrige elle-même.
#[derive(Debug)]
pub struct Coordonnees {
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
}

impl Coordonnees {
    pub fn valider(
        controle: &mut Controle,
        phone: Option<&str>,
        email: Option<&str>,
        address: Option<&str>,
    ) -> Self {
        let phone = controle.ligne("phone", phone, 30);
        if phone
            .as_deref()
            .is_some_and(|texte| !telephone_plausible(texte))
        {
            controle.refuser("phone", "Indiquez un numéro de 6 à 15 chiffres.");
        }
        let email = controle.ligne("email", email, 254);
        if email
            .as_deref()
            .is_some_and(|texte| !email_plausible(texte))
        {
            controle.refuser("email", "Indiquez une adresse e-mail valide.");
        }
        Self {
            phone,
            email,
            address: controle.libre("address", address, 300),
        }
    }
}

fn email_plausible(email: &str) -> bool {
    email.split_once('@').is_some_and(|(local, domaine)| {
        !local.is_empty()
            && domaine.contains('.')
            && !domaine.starts_with('.')
            && !domaine.ends_with('.')
            && !email.contains(char::is_whitespace)
            && email.matches('@').count() == 1
    })
}

fn telephone_plausible(telephone: &str) -> bool {
    let chiffres = telephone.chars().filter(char::is_ascii_digit).count();
    (6..=15).contains(&chiffres)
        && telephone
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '.' | '(' | ')' | '/'))
}

impl SaisieIdentite {
    pub fn valider(&self, controle: &mut Controle, aujourd_hui: NaiveDate) -> Identite {
        let last_name = controle.requis(
            "last_name",
            self.last_name.as_deref(),
            100,
            "Indiquez le nom.",
        );
        let first_name = controle.requis(
            "first_name",
            self.first_name.as_deref(),
            100,
            "Indiquez le prénom.",
        );
        let gender = controle.ligne("gender", self.gender.as_deref(), 1);
        if gender
            .as_deref()
            .is_some_and(|sexe| !matches!(sexe, "M" | "F"))
        {
            controle.refuser("gender", "Choisissez M ou F.");
        }
        if self.birth_date.is_some_and(|date| date >= aujourd_hui) {
            controle.refuser("birth_date", "La date de naissance doit être passée.");
        }
        let coordonnees = Coordonnees::valider(
            controle,
            self.phone.as_deref(),
            self.email.as_deref(),
            self.address.as_deref(),
        );
        Identite {
            middle_name: controle.ligne("middle_name", self.middle_name.as_deref(), 100),
            birth_date: self.birth_date,
            birth_place: controle.ligne("birth_place", self.birth_place.as_deref(), 120),
            nationality: controle.ligne("nationality", self.nationality.as_deref(), 80),
            last_name,
            first_name,
            gender,
            phone: coordonnees.phone,
            email: coordonnees.email,
            address: coordonnees.address,
        }
    }
}

impl Identite {
    fn cle(&self) -> String {
        cle_recherche(
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        )
    }

    /// Ce que l'audit retient ; téléphone et e-mail y sont masqués.
    pub fn pour_audit(&self) -> Value {
        json!({
            "last_name": self.last_name,
            "middle_name": self.middle_name,
            "first_name": self.first_name,
            "gender": self.gender,
            "birth_date": self.birth_date,
            "birth_place": self.birth_place,
            "nationality": self.nationality,
            "phone": self.phone,
            "email": self.email,
        })
    }
}

#[derive(sqlx::FromRow)]
struct Homonyme {
    #[sqlx(flatten)]
    personne: Personne,
    employee_id: Option<Uuid>,
    teacher_id: Option<Uuid>,
    tuteur: bool,
}

/// Refuse la création si une personne du même nom existe déjà, pour que
/// l'utilisateur choisisse entre rattacher sa fiche et créer un homonyme. Les
/// élèves sont écartés : leur identité n'a pas à être proposée ici.
pub async fn refuser_doublon(op: &mut Operation<'_>, identite: &Identite) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let homonymes: Vec<Homonyme> = sqlx::query_as(
        "SELECT p.id AS person_id, p.last_name, p.middle_name, p.first_name,
                e.id AS employee_id, t.id AS teacher_id, g.id IS NOT NULL AS tuteur
         FROM persons p
         LEFT JOIN employees e ON e.tenant_id = p.tenant_id AND e.person_id = p.id
         LEFT JOIN teachers t ON t.tenant_id = p.tenant_id AND t.person_id = p.id
         LEFT JOIN guardians g ON g.tenant_id = p.tenant_id AND g.person_id = p.id
         WHERE p.tenant_id = $1 AND p.search_name = $2
           AND (p.birth_date IS NULL OR $3::date IS NULL OR p.birth_date = $3)
           AND NOT EXISTS (SELECT 1 FROM students s
                            WHERE s.tenant_id = p.tenant_id AND s.person_id = p.id)
         ORDER BY p.created_at LIMIT 5",
    )
    .bind(tenant_id)
    .bind(identite.cle())
    .bind(identite.birth_date)
    .fetch_all(&mut **op)
    .await?;
    if homonymes.is_empty() {
        return Ok(());
    }
    let candidats: Vec<Value> = homonymes
        .iter()
        .map(|homonyme| {
            let mut profils = Vec::new();
            if homonyme.employee_id.is_some() {
                profils.push("employee");
            }
            if homonyme.teacher_id.is_some() {
                profils.push("teacher");
            }
            if homonyme.tuteur {
                profils.push("guardian");
            }
            json!({
                "person": homonyme.personne.en_json(),
                "employee_id": homonyme.employee_id,
                "teacher_id": homonyme.teacher_id,
                "profiles": profils,
            })
        })
        .collect();
    Err(ErreurApi::conflit(
        "POSSIBLE_DUPLICATE",
        "Une personne du même nom existe déjà. Rattachez sa fiche, ou confirmez qu'il s'agit d'une autre personne.",
    )
    .avec_donnees(json!({ "candidates": candidats })))
}

pub async fn creer(op: &mut Operation<'_>, identite: &Identite) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO persons
             (id, tenant_id, last_name, middle_name, first_name, gender, birth_date, birth_place,
              nationality, phone, email, address, search_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&identite.last_name)
    .bind(&identite.middle_name)
    .bind(&identite.first_name)
    .bind(&identite.gender)
    .bind(identite.birth_date)
    .bind(&identite.birth_place)
    .bind(&identite.nationality)
    .bind(&identite.phone)
    .bind(&identite.email)
    .bind(&identite.address)
    .bind(identite.cle())
    .execute(&mut **op)
    .await?;
    Ok(id)
}

/// Remplace l'identité (modification de la fiche).
pub async fn remplacer(
    op: &mut Operation<'_>,
    personne: Uuid,
    identite: &Identite,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE persons
         SET last_name = $3, middle_name = $4, first_name = $5, gender = $6, birth_date = $7,
             birth_place = $8, nationality = $9, phone = $10, email = $11, address = $12,
             search_name = $13, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(personne)
    .bind(&identite.last_name)
    .bind(&identite.middle_name)
    .bind(&identite.first_name)
    .bind(&identite.gender)
    .bind(identite.birth_date)
    .bind(&identite.birth_place)
    .bind(&identite.nationality)
    .bind(&identite.phone)
    .bind(&identite.email)
    .bind(&identite.address)
    .bind(identite.cle())
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Vérifie qu'une personne existante peut recevoir un profil du personnel, et
/// complète ses coordonnées vides sans rien écraser.
pub async fn completer(
    op: &mut Operation<'_>,
    personne: Uuid,
    saisie: &SaisieIdentite,
    aujourd_hui: NaiveDate,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    // Le nom vient de la fiche existante : seules les coordonnées sont lues.
    let mut controle = Controle::default();
    let ajouts = SaisieIdentite {
        last_name: Some("-".into()),
        first_name: Some("-".into()),
        middle_name: None,
        gender: saisie.gender.clone(),
        birth_date: saisie.birth_date,
        birth_place: saisie.birth_place.clone(),
        nationality: saisie.nationality.clone(),
        phone: saisie.phone.clone(),
        email: saisie.email.clone(),
        address: saisie.address.clone(),
    }
    .valider(&mut controle, aujourd_hui);
    controle.verifier()?;
    let trouvee = sqlx::query(
        "UPDATE persons
         SET gender = coalesce(gender, $3), birth_date = coalesce(birth_date, $4),
             birth_place = coalesce(birth_place, $5), nationality = coalesce(nationality, $6),
             phone = coalesce(phone, $7), email = coalesce(email, $8),
             address = coalesce(address, $9), version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(personne)
    .bind(&ajouts.gender)
    .bind(ajouts.birth_date)
    .bind(&ajouts.birth_place)
    .bind(&ajouts.nationality)
    .bind(&ajouts.phone)
    .bind(&ajouts.email)
    .bind(&ajouts.address)
    .execute(&mut **op)
    .await?
    .rows_affected()
        == 1;
    if trouvee {
        Ok(())
    } else {
        Err(ErreurApi::introuvable("Personne introuvable."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_coordonnees_invraisemblables_sont_refusees() {
        assert!(email_plausible("grace.kalala@ecole.cd"));
        for email in [
            "grace",
            "grace@ecole",
            "@ecole.cd",
            "a b@ecole.cd",
            "a@b@c.cd",
        ] {
            assert!(!email_plausible(email), "{email}");
        }
        assert!(telephone_plausible("+243 810 000 000"));
        assert!(!telephone_plausible("12"));
        assert!(!telephone_plausible("appelez-moi 0810000000"));
    }

    #[test]
    fn toutes_les_erreurs_d_identite_sont_rassemblees() {
        let jour = "2026-12-24".parse().expect("date");
        let mut controle = Controle::default();
        SaisieIdentite {
            gender: Some("X".into()),
            birth_date: Some(jour),
            phone: Some("12".into()),
            email: Some("grace".into()),
            ..SaisieIdentite::default()
        }
        .valider(&mut controle, jour);
        let texte = format!("{:?}", controle.verifier().expect_err("saisie invalide"));
        for champ in [
            "last_name",
            "first_name",
            "gender",
            "birth_date",
            "phone",
            "email",
        ] {
            assert!(texte.contains(&format!("{champ} : ")), "{champ}");
        }
    }
}
