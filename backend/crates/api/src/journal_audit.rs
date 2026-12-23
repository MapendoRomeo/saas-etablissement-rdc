//! Écriture centralisée du journal d'audit métier (US-18-01, FR-AUD-001,
//! FR-AUD-002, FR-AUD-007, architecture § 13.3 et § 13.4).
//!
//! Chaque entrée porte l'acteur, le tenant, l'action, la ressource, les
//! valeurs avant/après (`before_data`, `after_data`), l'horodatage (posé par
//! la base), l'adresse IP cliente, l'appareil et le `request_id`. Le journal
//! est une table dédiée (`audit_events`), distincte des logs techniques JSON
//! de l'observabilité ; ni l'IP ni l'appareil n'y sont journalisés côté logs.
//!
//! **Masquage** : avant insertion, les objets `metadata`, `avant` et `après`
//! passent par [`assainir_json`] :
//! - toute clé évoquant un secret (`password`, `token`, `secret`,
//!   `authorization`, `cookie`, `api_key`, `credential`, `signature`,
//!   `pin`, `cvv`, `iban`, `totp`, `recovery_codes`, `backup_codes`…) voit
//!   sa valeur remplacée par `[masqué]` ;
//! - les clés d'e-mail (`email`, `*_email`, `courriel`…) sont masquées avec
//!   la règle du journal (`a***@ecole.rdc`), sauf les clés déjà marquées
//!   `*_masked` (ex. `email_masked`, jamais re-masqué) ;
//! - les clés de téléphone (`phone`, `telephone`, `mobile`…) ne conservent
//!   que leurs deux derniers chiffres ;
//! - toute chaîne qui ressemble à un jeton (`Bearer …`, JWT, clé d'accès AWS
//!   `AKIA…`/`ASIA…`) est remplacée par `[masqué]` ;
//! - le parcours est récursif (objets et tableaux) et borné en profondeur.
//!
//! **Append-only** : seule l'insertion est faite ici ; la migration 0017 pose
//! un déclencheur qui refuse `UPDATE`, `DELETE` et `TRUNCATE` sur
//! `audit_events`, en plus du retrait des privilèges d'écriture à `app_rw`.

use std::net::IpAddr;

use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::iam::masquer_email;
use crate::observability::RequestContext;

/// Valeur de remplacement pour toute donnée sensible.
pub(crate) const VALEUR_MASQUEE: &str = "[masqué]";

const LONGUEUR_MAX_APPAREIL: usize = 128;
const PROFONDEUR_MAX_MASQUAGE: usize = 32;

/// Contexte d'une écriture d'audit : bornage tenant, acteur et éléments de
/// traçabilité de la requête (identifiant, IP validée, libellé d'appareil).
pub(crate) struct ContexteAudit<'a> {
    pub tenant_id: Uuid,
    pub acteur: Option<Uuid>,
    pub request_id: &'a str,
    pub ip: Option<&'a str>,
    pub appareil: Option<&'a str>,
}

impl<'a> ContexteAudit<'a> {
    /// Construit le contexte depuis le `RequestContext` de la requête et le
    /// tenant/acteur de l'événement.
    pub(crate) fn depuis_requete(
        tenant_id: Uuid,
        acteur: Option<Uuid>,
        context: &'a RequestContext,
    ) -> Self {
        Self {
            tenant_id,
            acteur,
            request_id: &context.request_id,
            ip: context.ip.as_deref(),
            appareil: context.appareil.as_deref(),
        }
    }
}

/// Description d'un événement à journaliser. `avant`/`apres` sont nuls pour
/// les événements sans changement d'état (authentification, tentative
/// refusée, export…) ; les métadonnées complètent toujours l'entrée.
pub(crate) struct EntreeAudit<'a> {
    pub action: &'a str,
    pub ressource_type: &'a str,
    pub ressource_id: Option<Uuid>,
    pub avant: Option<&'a Value>,
    pub apres: Option<&'a Value>,
    pub metadata: &'a Value,
}

/// Insère une entrée d'audit complète dans la transaction (ou la connexion)
/// fournie. Les valeurs JSON sont masquées, l'IP est revalidée et normalisée
/// (toute valeur non IP est ignorée) et l'appareil est borné.
pub(crate) async fn ecrire_evenement(
    conn: &mut PgConnection,
    contexte: &ContexteAudit<'_>,
    entree: EntreeAudit<'_>,
) -> Result<(), sqlx::Error> {
    // US-18-02 : une action sensible non déclarée dans la matrice d'audit ne
    // doit jamais être écrite silencieusement.
    crate::audit_matrice::verifier_action(entree.action).map_err(sqlx::Error::Protocol)?;
    let metadata = assainir_json(entree.metadata);
    let avant = entree.avant.map(assainir_json);
    let apres = entree.apres.map(assainir_json);
    let ip = contexte
        .ip
        .and_then(|brut| brut.trim().parse::<IpAddr>().ok())
        .map(|adresse| adresse.to_string());
    let appareil = contexte
        .appareil
        .map(nettoyer_appareil)
        .filter(|valeur| !valeur.is_empty());

    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, resource_id,
              before_data, after_data, metadata, ip_address, device, request_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8::jsonb, $9::jsonb,
                 $10::text::inet, $11, $12)",
    )
    .bind(Uuid::now_v7())
    .bind(contexte.tenant_id)
    .bind(contexte.acteur)
    .bind(entree.action)
    .bind(entree.ressource_type)
    .bind(entree.ressource_id)
    .bind(avant.as_ref().map(Value::to_string))
    .bind(apres.as_ref().map(Value::to_string))
    .bind(metadata.to_string())
    .bind(ip)
    .bind(appareil)
    .bind(contexte.request_id)
    .execute(&mut *conn)
    .await
    .map(|_| ())
}

/// Retourne une copie masquée d'une valeur JSON (voir les règles du module).
/// Les données d'origine ne sont jamais modifiées.
pub(crate) fn assainir_json(valeur: &Value) -> Value {
    let mut copie = valeur.clone();
    masquer_valeur(&mut copie, 0);
    copie
}

fn masquer_valeur(valeur: &mut Value, profondeur: usize) {
    if profondeur >= PROFONDEUR_MAX_MASQUAGE {
        if !valeur.is_null() {
            *valeur = Value::String(VALEUR_MASQUEE.to_string());
        }
        return;
    }
    match valeur {
        Value::Object(carte) => {
            for (cle, contenu) in carte.iter_mut() {
                let normalisee = normaliser_cle(cle);
                if cle_sensible(&normalisee) {
                    *contenu = Value::String(VALEUR_MASQUEE.to_string());
                } else if cle_email(&normalisee) {
                    masquer_valeur_email(contenu);
                } else if cle_telephone(&normalisee) {
                    masquer_valeur_telephone(contenu);
                } else {
                    masquer_valeur(contenu, profondeur + 1);
                }
            }
        }
        Value::Array(elements) => {
            for element in elements.iter_mut() {
                masquer_valeur(element, profondeur + 1);
            }
        }
        Value::String(texte) if texte_sensible(texte) => {
            *texte = VALEUR_MASQUEE.to_string();
        }
        _ => {}
    }
}

fn masquer_valeur_email(valeur: &mut Value) {
    match valeur {
        Value::String(texte) => *texte = masquer_email(texte),
        Value::Array(elements) => {
            for element in elements.iter_mut() {
                if let Value::String(texte) = element {
                    *texte = masquer_email(texte);
                } else if !element.is_null() {
                    *element = Value::String(VALEUR_MASQUEE.to_string());
                }
            }
        }
        Value::Null => {}
        _ => *valeur = Value::String(VALEUR_MASQUEE.to_string()),
    }
}

fn masquer_valeur_telephone(valeur: &mut Value) {
    match valeur {
        Value::String(texte) => *texte = masquer_telephone(texte),
        Value::Array(elements) => {
            for element in elements.iter_mut() {
                if let Value::String(texte) = element {
                    *texte = masquer_telephone(texte);
                } else if !element.is_null() {
                    *element = Value::String(VALEUR_MASQUEE.to_string());
                }
            }
        }
        Value::Null => {}
        _ => *valeur = Value::String(VALEUR_MASQUEE.to_string()),
    }
}

fn masquer_telephone(texte: &str) -> String {
    let chiffres: Vec<char> = texte.chars().filter(char::is_ascii_digit).collect();
    if chiffres.len() >= 4 {
        let fin: String = chiffres[chiffres.len() - 2..].iter().collect();
        format!("••••{fin}")
    } else {
        VALEUR_MASQUEE.to_string()
    }
}

fn normaliser_cle(cle: &str) -> String {
    cle.trim().to_ascii_lowercase().replace('-', "_")
}

/// Fragments de clé (après normalisation) désignant une donnée secrète.
const FRAGMENTS_SENSIBLES: &[&str] = &[
    "password",
    "passwd",
    "mot_de_passe",
    "secret",
    "token",
    "jeton",
    "authorization",
    "cookie",
    "api_key",
    "apikey",
    "private_key",
    "credential",
    "signature",
];

/// Clés sensibles courtes ou composées, comparées exactement (pour éviter de
/// masquer un compteur comme `recovery_codes_generated`).
const CLES_SENSIBLES: &[&str] = &[
    "pin",
    "code_pin",
    "cvv",
    "cvc",
    "card_number",
    "numero_carte",
    "iban",
    "totp",
    "recovery_codes",
    "backup_codes",
];

fn cle_sensible(normalisee: &str) -> bool {
    CLES_SENSIBLES.contains(&normalisee)
        || FRAGMENTS_SENSIBLES
            .iter()
            .any(|fragment| normalisee.contains(fragment))
}

fn cle_deja_masquee(normalisee: &str) -> bool {
    normalisee.ends_with("_masked") || normalisee.starts_with("masked_")
}

fn cle_email(normalisee: &str) -> bool {
    if cle_deja_masquee(normalisee) {
        return false;
    }
    matches!(
        normalisee,
        "email" | "e_mail" | "mail" | "courriel" | "adresse_email"
    ) || normalisee.ends_with("_email")
}

fn cle_telephone(normalisee: &str) -> bool {
    if cle_deja_masquee(normalisee) {
        return false;
    }
    matches!(
        normalisee,
        "phone" | "telephone" | "tel" | "mobile" | "whatsapp"
    ) || normalisee.ends_with("_phone")
        || normalisee.ends_with("_telephone")
}

/// Détecte une chaîne qui ressemble à un jeton d'accès ou une clé.
fn texte_sensible(texte: &str) -> bool {
    let compact = texte.trim();
    if compact.is_empty() {
        return false;
    }
    let minuscule = compact.to_ascii_lowercase();
    if minuscule.starts_with("bearer ") || minuscule.starts_with("basic ") {
        return true;
    }
    // JWT : trois segments base64url séparés par des points, en-tête JSON `eyJ`.
    if minuscule.starts_with("eyj")
        && compact.len() >= 20
        && compact.matches('.').count() == 2
        && compact
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return true;
    }
    // Clé d'accès AWS : préfixe AKIA/ASIA suivi de 16 caractères majuscules.
    (compact.starts_with("AKIA") || compact.starts_with("ASIA"))
        && compact.len() == 20
        && compact
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn nettoyer_appareil(brut: &str) -> String {
    let nettoye: String = brut
        .chars()
        .map(|caractere| {
            if caractere.is_control() {
                ' '
            } else {
                caractere
            }
        })
        .collect();
    let compact = nettoye.split_whitespace().collect::<Vec<_>>().join(" ");
    compact
        .chars()
        .take(LONGUEUR_MAX_APPAREIL)
        .collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn les_donnees_sensibles_sont_masquees_sans_toucher_aux_champs_utiles() {
        let brut = json!({
            "user_id": "0190c0de-0000-7000-8000-000000000001",
            "email_masked": "j***@ecole.rdc",
            "role_code": "ENSEIGNANT",
            "role_name": "Enseignant",
            "reason": "refresh_token_reuse",
            "recovery_codes_generated": 8,
            "password": "Secret!2026",
            "mot_de_passe": "Secret!2026",
            "refresh_token": "abc.def.ghi",
            "api_key": "sk_live_123",
            "email": "jean.dupont@ecole.rdc",
            "contact_email": "parent@ecole.rdc",
            "telephone": "+243 810 123 456",
            "pin": "1234",
        });
        let masque = assainir_json(&brut);
        assert_eq!(masque["user_id"], brut["user_id"]);
        assert_eq!(masque["email_masked"], "j***@ecole.rdc");
        assert_eq!(masque["role_code"], "ENSEIGNANT");
        assert_eq!(masque["reason"], "refresh_token_reuse");
        assert_eq!(masque["recovery_codes_generated"], 8);
        assert_eq!(masque["password"], VALEUR_MASQUEE);
        assert_eq!(masque["mot_de_passe"], VALEUR_MASQUEE);
        assert_eq!(masque["refresh_token"], VALEUR_MASQUEE);
        assert_eq!(masque["api_key"], VALEUR_MASQUEE);
        assert_eq!(masque["email"], "j***@ecole.rdc");
        assert_eq!(masque["contact_email"], "p***@ecole.rdc");
        assert_eq!(masque["telephone"], "••••56");
        assert_eq!(masque["pin"], VALEUR_MASQUEE);
        // La valeur d'origine n'est pas modifiée.
        assert_eq!(brut["password"], "Secret!2026");
    }

    #[test]
    fn le_masquage_est_recursif_dans_les_objets_et_tableaux() {
        let brut = json!({
            "scopes": [
                { "scope_type": "class", "scope_id": null }
            ],
            "filters": { "email": "a@b.rdc", "token": "x" },
            "attempts": [ { "secret": "s", "label": "ok" } ],
            "nested": { "deep": { "password_hash": "hash", "device": "Chrome · Windows" } },
        });
        let masque = assainir_json(&brut);
        assert_eq!(masque["scopes"][0]["scope_type"], "class");
        assert_eq!(masque["filters"]["email"], "a***@b.rdc");
        assert_eq!(masque["filters"]["token"], VALEUR_MASQUEE);
        assert_eq!(masque["attempts"][0]["secret"], VALEUR_MASQUEE);
        assert_eq!(masque["attempts"][0]["label"], "ok");
        assert_eq!(masque["nested"]["deep"]["password_hash"], VALEUR_MASQUEE);
        assert_eq!(masque["nested"]["deep"]["device"], "Chrome · Windows");
    }

    #[test]
    fn les_jetons_dans_les_chaines_sont_masques_et_la_profondeur_est_bornee() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signature";
        let masque = assainir_json(&json!({
            "authorization": "Bearer abc",
            "header": format!("Bearer {jwt}"),
            "raw": jwt,
            "aws": "AKIAIOSFODNN7EXAMPLE",
            "texte": "valeur ordinaire",
        }));
        assert_eq!(masque["authorization"], VALEUR_MASQUEE);
        assert_eq!(masque["header"], VALEUR_MASQUEE);
        assert_eq!(masque["raw"], VALEUR_MASQUEE);
        assert_eq!(masque["aws"], VALEUR_MASQUEE);
        assert_eq!(masque["texte"], "valeur ordinaire");

        // Au-delà de la profondeur maximale, le contenu non nul est masqué.
        let mut profond = json!("feuille");
        for _ in 0..(PROFONDEUR_MAX_MASQUAGE + 2) {
            profond = json!({ "niveau": profond });
        }
        let masque_profond = assainir_json(&profond);
        assert!(!masque_profond.to_string().contains("feuille"));
    }

    #[test]
    fn le_contexte_audit_reprend_ip_et_appareil_de_la_requete() {
        let context = RequestContext {
            request_id: "req_test".to_string(),
            trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".to_string(),
            ip: Some("203.0.113.7".to_string()),
            appareil: Some("Chrome · Windows".to_string()),
        };
        let tenant = Uuid::now_v7();
        let acteur = Uuid::now_v7();
        let contexte = ContexteAudit::depuis_requete(tenant, Some(acteur), &context);
        assert_eq!(contexte.tenant_id, tenant);
        assert_eq!(contexte.acteur, Some(acteur));
        assert_eq!(contexte.request_id, "req_test");
        assert_eq!(contexte.ip, Some("203.0.113.7"));
        assert_eq!(contexte.appareil, Some("Chrome · Windows"));

        // Nettoyage de l'appareil : caractères de contrôle et longueur bornée.
        assert_eq!(
            nettoyer_appareil("  Chrome\t\r\nWindows  "),
            "Chrome Windows"
        );
        let long = format!("Appareil {}", "x".repeat(500));
        assert_eq!(
            nettoyer_appareil(&long).chars().count(),
            LONGUEUR_MAX_APPAREIL
        );
    }
}
