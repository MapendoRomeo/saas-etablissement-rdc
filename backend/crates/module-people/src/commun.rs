//! Contrôles de saisie et formes JSON partagés par les ressources du module.

use axum::extract::{FromRequestParts, Path};
use axum::http::request::Parts;
use chrono::{Duration, NaiveDate, Utc};
use kernel::texte::{cle_recherche, nom_affiche, normaliser};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

/// Identifiant de ressource dans le chemin. Un identifiant mal formé répond
/// `404`, comme un identifiant inconnu.
pub struct Identifiant(pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for Identifiant {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, etat: &S) -> Result<Self, Self::Rejection> {
        Path::<String>::from_request_parts(parts, etat)
            .await
            .ok()
            .and_then(|Path(brut)| Uuid::parse_str(&brut).ok())
            .map(Self)
            .ok_or_else(|| ErreurApi::introuvable("Élément introuvable."))
    }
}

/// Date du jour. La RDC couvre UTC+1 et UTC+2 : on retient la plus avancée
/// pour ne jamais refuser « aujourd'hui » à un établissement.
pub fn aujourdhui() -> NaiveDate {
    (Utc::now() + Duration::hours(2)).date_naive()
}

/// Rassemble toutes les erreurs de saisie au format `champ : message`.
#[derive(Default)]
pub struct Controle {
    erreurs: Vec<String>,
    prefixe: String,
}

impl Controle {
    pub fn signaler(&mut self, champ: &str, message: &str) {
        self.erreurs
            .push(format!("{}{champ} : {message}", self.prefixe));
    }

    /// Contrôle un élément imbriqué : ses champs sont nommés `prefixe.champ`.
    pub fn sous<T>(&mut self, prefixe: &str, controler: impl FnOnce(&mut Self) -> T) -> T {
        let parent = std::mem::replace(&mut self.prefixe, format!("{prefixe}."));
        let resultat = controler(self);
        self.prefixe = parent;
        resultat
    }

    /// Erreurs relevées, au format `champ : message` : l'import les range par colonne.
    pub fn constats(self) -> Vec<String> {
        self.erreurs
    }

    pub fn terminer(self) -> Result<(), ErreurApi> {
        if self.erreurs.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.erreurs))
        }
    }

    pub fn texte(&mut self, champ: &str, valeur: Option<&str>, max: usize) -> Option<String> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        if texte.chars().count() > max {
            self.signaler(champ, &format!("{max} caractères au plus."));
            return None;
        }
        Some(texte.to_string())
    }

    pub fn requis(
        &mut self,
        champ: &str,
        valeur: Option<&str>,
        max: usize,
        message: &str,
    ) -> String {
        if valeur.is_none_or(|texte| texte.trim().is_empty()) {
            self.signaler(champ, message);
            return String::new();
        }
        self.texte(champ, valeur, max).unwrap_or_default()
    }

    pub fn date(&mut self, champ: &str, valeur: Option<&str>) -> Option<NaiveDate> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        let date = NaiveDate::parse_from_str(texte, "%Y-%m-%d").ok();
        if date.is_none() {
            self.signaler(champ, "Date invalide (format AAAA-MM-JJ).");
        }
        date
    }

    /// Date du jour par défaut, jamais dans le futur.
    pub fn date_passee(&mut self, champ: &str, valeur: Option<&str>) -> NaiveDate {
        let jour = aujourdhui();
        let date = self.date(champ, valeur).unwrap_or(jour);
        if date > jour {
            self.signaler(champ, "La date ne peut pas être dans le futur.");
        }
        date
    }

    pub fn choix(&mut self, champ: &str, valeur: Option<&str>, admis: &[&str]) -> Option<String> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        if admis.contains(&texte) {
            Some(texte.to_string())
        } else {
            self.signaler(champ, "Choix inconnu.");
            None
        }
    }

    /// Colonne de tri d'une liste, `-champ` pour l'ordre inverse.
    pub fn tri(&mut self, valeur: Option<&str>, admis: &[&str]) -> Option<String> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        self.choix("sort", texte.strip_prefix('-').or(Some(texte)), admis)
            .map(|_| texte.to_string())
    }

    pub fn telephone(&mut self, champ: &str, valeur: Option<&str>) -> Option<String> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        let numero = normaliser_telephone(texte);
        if numero.is_none() {
            self.signaler(
                champ,
                "Numéro invalide. Exemple : 0812 345 678 ou +243 812 345 678.",
            );
        }
        numero
    }

    pub fn email(&mut self, champ: &str, valeur: Option<&str>) -> Option<String> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        let adresse = normaliser_email(texte);
        if adresse.is_none() {
            self.signaler(champ, "Adresse e-mail invalide. Exemple : nom@domaine.cd.");
        }
        adresse
    }

    pub fn uuid(&mut self, champ: &str, valeur: Option<&str>) -> Option<Uuid> {
        let texte = valeur.map(str::trim).filter(|texte| !texte.is_empty())?;
        let id = Uuid::parse_str(texte).ok();
        if id.is_none() {
            self.signaler(champ, "Identifiant invalide.");
        }
        id
    }
}

/// Identifiant obligatoire ; `message` si le champ est vide.
pub fn exiger_id(
    controle: &mut Controle,
    champ: &str,
    valeur: Option<&str>,
    message: &str,
) -> Uuid {
    if valeur.is_none_or(|texte| texte.trim().is_empty()) {
        controle.signaler(champ, message);
    }
    controle.uuid(champ, valeur).unwrap_or_default()
}

/// Numéro au format international. Un numéro local (`081…` ou `81…`) reçoit
/// l'indicatif de la RDC ; un numéro étranger doit porter le sien.
pub fn normaliser_telephone(saisie: &str) -> Option<String> {
    if saisie
        .chars()
        .any(|c| !(c.is_ascii_digit() || c.is_whitespace() || "+-./()".contains(c)))
    {
        return None;
    }
    let chiffres: String = saisie.chars().filter(char::is_ascii_digit).collect();
    let numero = if saisie.trim_start().starts_with('+') {
        chiffres
    } else if let Some(reste) = chiffres.strip_prefix("00") {
        reste.to_string()
    } else if chiffres.len() == 10 && chiffres.starts_with('0') {
        format!("243{}", &chiffres[1..])
    } else if chiffres.len() == 9 && !chiffres.starts_with('0') {
        format!("243{chiffres}")
    } else {
        chiffres
    };
    let longueur_admise = if numero.starts_with("243") {
        numero.len() == 12
    } else {
        (8..=15).contains(&numero.len()) && !numero.starts_with('0')
    };
    longueur_admise.then(|| format!("+{numero}"))
}

fn normaliser_email(saisie: &str) -> Option<String> {
    let adresse = saisie.trim().to_lowercase();
    let (local, domaine) = adresse.split_once('@')?;
    let valide = adresse.chars().count() <= 254
        && !adresse.chars().any(char::is_whitespace)
        && !local.is_empty()
        && !domaine.contains('@')
        && domaine.contains('.')
        && !domaine.starts_with('.')
        && !domaine.ends_with('.')
        && !adresse.contains("..");
    valide.then_some(adresse)
}

/// Motifs `LIKE` d'une recherche par nom : chaque mot doit être présent, dans
/// n'importe quel ordre. Vide = pas de filtre.
pub fn motifs_recherche(saisie: Option<&str>) -> Vec<String> {
    normaliser(saisie.unwrap_or_default())
        .split_whitespace()
        .map(motif_contenu)
        .collect()
}

/// `%texte%`, caractères spéciaux de `LIKE` neutralisés.
pub fn motif_contenu(texte: &str) -> String {
    let mut motif = String::with_capacity(texte.len() + 2);
    motif.push('%');
    for caractere in texte.chars() {
        if matches!(caractere, '%' | '_' | '\\') {
            motif.push('\\');
        }
        motif.push(caractere);
    }
    motif.push('%');
    motif
}

/// Champs d'identité reçus du client ; contrôlés par [`Identite::controler`].
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct IdentiteSaisie {
    pub last_name: Option<String>,
    pub middle_name: Option<String>,
    pub first_name: Option<String>,
    pub gender: Option<String>,
    pub birth_date: Option<String>,
    pub birth_place: Option<String>,
    pub nationality: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Identite {
    pub nom: String,
    pub post_nom: Option<String>,
    pub prenom: String,
    pub genre: Option<String>,
    pub naissance: Option<NaiveDate>,
    pub lieu: Option<String>,
    pub nationalite: Option<String>,
    pub telephone: Option<String>,
    pub email: Option<String>,
    pub adresse: Option<String>,
}

impl Identite {
    /// `complement` termine les messages : « de l'élève », « du tuteur ».
    pub fn controler(controle: &mut Controle, saisie: &IdentiteSaisie, complement: &str) -> Self {
        let naissance = controle.date("birth_date", saisie.birth_date.as_deref());
        if let Some(date) = naissance {
            if date >= aujourdhui() {
                controle.signaler("birth_date", "La date de naissance doit être passée.");
            } else if date < NaiveDate::from_ymd_opt(1900, 1, 1).unwrap_or_default() {
                controle.signaler("birth_date", "Vérifiez l'année de naissance.");
            }
        }
        Self {
            nom: controle.requis(
                "last_name",
                saisie.last_name.as_deref(),
                100,
                &format!("Indiquez le nom {complement}."),
            ),
            post_nom: controle.texte("middle_name", saisie.middle_name.as_deref(), 100),
            prenom: controle.requis(
                "first_name",
                saisie.first_name.as_deref(),
                100,
                &format!("Indiquez le prénom {complement}."),
            ),
            genre: controle.choix("gender", saisie.gender.as_deref(), &["M", "F"]),
            naissance,
            lieu: controle.texte("birth_place", saisie.birth_place.as_deref(), 120),
            nationalite: controle.texte("nationality", saisie.nationality.as_deref(), 80),
            telephone: controle.telephone("phone", saisie.phone.as_deref()),
            email: controle.email("email", saisie.email.as_deref()),
            adresse: controle.texte("address", saisie.address.as_deref(), 300),
        }
    }

    /// Nom complet normalisé, comme `persons.search_name`.
    pub fn cle(&self) -> String {
        cle_recherche(&self.nom, self.post_nom.as_deref(), &self.prenom)
    }

    /// Mots du nom triés : « Kabila Aline » et « Aline Kabila » se valent,
    /// l'inversion du nom et du prénom étant l'erreur de saisie la plus
    /// fréquente.
    pub fn mots(&self) -> Vec<String> {
        let mut mots: Vec<String> = self.cle().split(' ').map(str::to_string).collect();
        mots.sort_unstable();
        mots
    }

    pub async fn inserer(&self, op: &mut Operation<'_>) -> Result<Uuid, ErreurApi> {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO persons
                 (id, tenant_id, last_name, middle_name, first_name, gender, birth_date,
                  birth_place, nationality, phone, email, address, search_name)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(op.acteur.tenant_id())
        .bind(&self.nom)
        .bind(&self.post_nom)
        .bind(&self.prenom)
        .bind(&self.genre)
        .bind(self.naissance)
        .bind(&self.lieu)
        .bind(&self.nationalite)
        .bind(&self.telephone)
        .bind(&self.email)
        .bind(&self.adresse)
        .bind(cle_recherche(
            &self.nom,
            self.post_nom.as_deref(),
            &self.prenom,
        ))
        .execute(&mut **op)
        .await?;
        Ok(id)
    }

    pub async fn modifier(&self, op: &mut Operation<'_>, personne: Uuid) -> Result<(), ErreurApi> {
        sqlx::query(
            "UPDATE persons
             SET last_name = $3, middle_name = $4, first_name = $5, gender = $6, birth_date = $7,
                 birth_place = $8, nationality = $9, phone = $10, email = $11, address = $12,
                 search_name = $13, updated_at = now(), version = version + 1
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(op.acteur.tenant_id())
        .bind(personne)
        .bind(&self.nom)
        .bind(&self.post_nom)
        .bind(&self.prenom)
        .bind(&self.genre)
        .bind(self.naissance)
        .bind(&self.lieu)
        .bind(&self.nationalite)
        .bind(&self.telephone)
        .bind(&self.email)
        .bind(&self.adresse)
        .bind(cle_recherche(
            &self.nom,
            self.post_nom.as_deref(),
            &self.prenom,
        ))
        .execute(&mut **op)
        .await?;
        Ok(())
    }

    /// Valeurs d'audit ; téléphone et e-mail y sont masqués par le journal.
    pub fn en_json(&self) -> Value {
        json!({
            "last_name": self.nom, "middle_name": self.post_nom, "first_name": self.prenom,
            "gender": self.genre, "birth_date": self.naissance, "birth_place": self.lieu,
            "nationality": self.nationalite, "phone": self.telephone, "email": self.email,
            "address": self.adresse,
        })
    }
}

/// Champs réellement modifiés, avant et après ; `None` si rien n'a changé.
pub fn ecart(avant: &Value, apres: &Value) -> Option<(Value, Value)> {
    let (Some(ancien), Some(nouveau)) = (avant.as_object(), apres.as_object()) else {
        return None;
    };
    let (mut gauche, mut droite) = (Map::new(), Map::new());
    for (cle, valeur) in nouveau {
        let precedente = ancien.get(cle).unwrap_or(&Value::Null);
        if precedente != valeur {
            gauche.insert(cle.clone(), precedente.clone());
            droite.insert(cle.clone(), valeur.clone());
        }
    }
    (!droite.is_empty()).then_some((Value::Object(gauche), Value::Object(droite)))
}

/// `PersonRef` des contrats.
pub fn personne_ref(id: Uuid, nom: &str, post_nom: Option<&str>, prenom: &str) -> Value {
    json!({
        "id": id, "last_name": nom, "middle_name": post_nom, "first_name": prenom,
        "display_name": nom_affiche(nom, post_nom, prenom),
    })
}

/// `StudentRef` des contrats : identité de l'élève et matricule.
pub fn eleve_ref(
    id: Uuid,
    matricule: &str,
    nom: &str,
    post_nom: Option<&str>,
    prenom: &str,
) -> Value {
    let mut reference = personne_ref(id, nom, post_nom, prenom);
    reference["matricule"] = json!(matricule);
    reference
}

/// `ClassRef` des contrats, ou `null`.
pub fn classe_ref(id: Option<Uuid>, nom: Option<&str>) -> Value {
    match (id, nom) {
        (Some(id), Some(nom)) => json!({ "id": id, "display_name": nom }),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_numeros_locaux_recoivent_l_indicatif_du_pays() {
        for saisie in [
            "081 234 56 78",
            "81-234-56-78",
            "00243812345678",
            "+243 81 234 56 78",
        ] {
            assert_eq!(
                normaliser_telephone(saisie).as_deref(),
                Some("+243812345678"),
                "{saisie}"
            );
        }
        assert_eq!(
            normaliser_telephone("+33 6 12 34 56 78").as_deref(),
            Some("+33612345678")
        );
        for invalide in [
            "12",
            "081 234",
            "+243 81 234",
            "numéro",
            "0812345678901234567",
        ] {
            assert_eq!(normaliser_telephone(invalide), None, "{invalide}");
        }
    }

    #[test]
    fn les_adresses_sont_normalisees_ou_refusees() {
        assert_eq!(
            normaliser_email(" Irene.Kabila@Exemple.CD ").as_deref(),
            Some("irene.kabila@exemple.cd")
        );
        for invalide in ["irene", "a@b", "a@@b.cd", "a b@c.cd", "a@.cd", "a@b..cd"] {
            assert_eq!(normaliser_email(invalide), None, "{invalide}");
        }
    }

    #[test]
    fn la_recherche_neutralise_les_jokers() {
        assert_eq!(
            motifs_recherche(Some(" ÉLODIE  Kab%")),
            ["%elodie%", "%kab\\%%"]
        );
        assert!(motifs_recherche(None).is_empty());
    }

    #[test]
    fn les_mots_du_nom_ignorent_l_ordre() {
        let identite = |nom: &str, prenom: &str| Identite {
            nom: nom.into(),
            prenom: prenom.into(),
            ..Identite::default()
        };
        assert_eq!(
            identite("Kabila", "Aline").mots(),
            identite("ALINE", "Kabilà").mots()
        );
    }

    #[test]
    fn l_ecart_ne_retient_que_les_champs_modifies() {
        let avant = json!({ "a": 1, "b": "x" });
        assert_eq!(ecart(&avant, &avant), None);
        assert_eq!(
            ecart(&avant, &json!({ "a": 2, "b": "x" })),
            Some((json!({ "a": 1 }), json!({ "a": 2 })))
        );
    }
}
