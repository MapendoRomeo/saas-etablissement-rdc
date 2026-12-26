//! Tests d'intégration du module Documents (E-15). Le stockage S3 et `clamd`
//! sont des doublures locales ; rien ici n'a été joué contre MinIO ou ClamAV.

mod acces;
mod analyse;
mod classes;
mod conservation;
mod depot;
mod faux_services;
mod pieces;
mod reserves;

use std::sync::Arc;

use axum::http::StatusCode;
use faux_services::{Clamd, FauxS3, demarrer_clamd};
use module_document::analyse::{Demande, Issue, abandonner, traiter};
use module_document::antivirus::Analyseur;
use module_document::stockage::Stockage;
use module_document::{Services, routes_avec};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

pub const CHEMIN: &str = "/api/v1/documents";
pub const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n%%EOF\n";

/// Établissement, stockage et services d'un test.
pub struct Atelier {
    pub banc: Banc,
    pub s3: FauxS3,
    pub services: Services,
}

impl Atelier {
    pub async fn nouveau(clamd: Option<Clamd>) -> Self {
        let s3 = FauxS3::demarrer().await;
        let analyseur = match clamd {
            Some(comportement) => {
                let adresse = demarrer_clamd(comportement).await;
                Some(Arc::new(
                    Analyseur::nouveau(&adresse)
                        .expect("adresse")
                        .avec_delai(std::time::Duration::from_secs(1)),
                ))
            }
            None => None,
        };
        let services = Services {
            stockage: Some(Arc::new(
                Stockage::nouveau(s3.config.clone()).expect("client"),
            )),
            analyseur,
        };
        Self {
            banc: Banc::nouveau(routes_avec(services.clone())).await,
            s3,
            services,
        }
    }

    pub async fn demander(&self, compte: &Compte, saisie: Value) -> (StatusCode, Value) {
        self.banc
            .appeler("POST", CHEMIN, compte, Some(saisie))
            .await
    }

    pub async fn envoyer(&self, url: &str, contenu: &[u8]) -> u16 {
        reqwest::Client::new()
            .put(url)
            .header("Content-Type", "application/pdf")
            .body(contenu.to_vec())
            .send()
            .await
            .expect("envoi au stockage")
            .status()
            .as_u16()
    }

    /// Demande, envoi et finalisation ; renvoie l'identifiant.
    pub async fn deposer(&self, compte: &Compte, saisie: Value, contenu: &[u8]) -> Uuid {
        let (statut, corps) = self.demander(compte, saisie).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        let url = corps["upload"]["url"].as_str().expect("URL");
        assert_eq!(self.envoyer(url, contenu).await, 200);
        let id = identifiant(&corps["document"]);
        let (statut, corps) = self
            .banc
            .appeler("POST", &format!("{CHEMIN}/{id}/complete"), compte, None)
            .await;
        assert_eq!(
            (statut, &corps["status"]),
            (StatusCode::OK, &"uploaded".into()),
            "{corps}"
        );
        id
    }

    /// Joue l'événement de réception comme le worker.
    pub async fn analyser(&self, id: Uuid) -> Result<Issue, String> {
        let payload = json!({ "document_id": id });
        let demande = self.reception(&payload);
        traiter(&self.banc.etat.tenant_db, &self.services, &demande).await
    }

    /// Joue l'abandon de l'événement après sa dernière reprise.
    pub async fn abandonner(&self, id: Uuid) {
        let payload = json!({ "document_id": id });
        let demande = self.reception(&payload);
        abandonner(&self.banc.etat.tenant_db, &demande, "analyseur injoignable")
            .await
            .expect("abandon enregistré");
    }

    fn reception<'a>(&self, payload: &'a Value) -> Demande<'a> {
        Demande {
            event_id: Uuid::now_v7(),
            event_type: "document.uploaded",
            tenant_id: self.banc.tenant,
            payload,
        }
    }

    pub async fn deposer_et_analyser(&self, compte: &Compte, saisie: Value) -> Uuid {
        let id = self.deposer(compte, saisie, PDF).await;
        assert_eq!(self.analyser(id).await, Ok(Issue::Termine));
        id
    }

    pub async fn lire(&self, compte: &Compte, id: Uuid) -> (StatusCode, Value) {
        self.banc
            .appeler("GET", &format!("{CHEMIN}/{id}"), compte, None)
            .await
    }

    pub async fn telecharger(&self, compte: &Compte, id: Uuid) -> (StatusCode, Value) {
        self.banc
            .appeler("GET", &format!("{CHEMIN}/{id}/download"), compte, None)
            .await
    }

    pub async fn evenements(&self, type_evenement: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox_events WHERE tenant_id = $1 AND event_type = $2",
        )
        .bind(self.banc.tenant)
        .bind(type_evenement)
        .fetch_one(&self.banc.admin)
        .await
        .expect("événements")
    }
}

pub fn identifiant(document: &Value) -> Uuid {
    document["id"].as_str().expect("id").parse().expect("UUID")
}

/// Saisie valide pour un PDF de l'entité donnée.
pub fn saisie(owner_type: &str, owner_id: Option<Uuid>, category: &str) -> Value {
    json!({
        "owner_type": owner_type,
        "owner_id": owner_id,
        "category": category,
        "title": "Attestation de naissance",
        "original_filename": "Attestation.pdf",
        "mime_type": "application/pdf",
        "size_bytes": PDF.len(),
    })
}

pub fn avec(mut base: Value, champs: Value) -> Value {
    for (cle, valeur) in champs.as_object().expect("objet") {
        base[cle] = valeur.clone();
    }
    base
}
