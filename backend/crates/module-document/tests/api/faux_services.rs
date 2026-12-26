//! Faux stockage S3 et faux `clamd`, sur des ports locaux. Le stockage vérifie
//! que l'URL reçue est exactement celle qu'il aurait signée : méthode, clé et
//! durée comprises.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDateTime;
use kernel::TenantId;
use tenant_db::storage::{StorageConfig, TenantStorage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Contenu que le faux analyseur déclare infecté.
pub const MARQUEUR_INFECTE: &[u8] = b"CONTENU-DECLARE-INFECTE-PAR-LE-TEST";

#[derive(Clone, Debug)]
pub struct Objet {
    pub contenu: Vec<u8>,
    pub mime: String,
    pub disposition: String,
}

#[derive(Clone)]
pub struct FauxS3 {
    pub config: StorageConfig,
    objets: Arc<Mutex<HashMap<String, Objet>>>,
}

impl FauxS3 {
    pub async fn demarrer() -> Self {
        let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("port");
        let adresse = ecoute.local_addr().expect("adresse");
        let config = StorageConfig::nouveau(
            &format!("http://{adresse}"),
            "us-east-1",
            "documents-test",
            "acces-de-test",
            "secret-de-test-non-reel",
        )
        .expect("configuration");
        let faux = Self {
            config,
            objets: Arc::default(),
        };
        let app = Router::new().fallback(servir).with_state(faux.clone());
        tokio::spawn(async move { axum::serve(ecoute, app).await });
        faux
    }

    pub fn objet(&self, cle: &str) -> Option<Objet> {
        self.objets.lock().expect("verrou").get(cle).cloned()
    }

    pub fn cles(&self) -> Vec<String> {
        self.objets
            .lock()
            .expect("verrou")
            .keys()
            .cloned()
            .collect()
    }

    /// URL que le vrai service accepterait pour cette requête.
    fn signature_valide(&self, methode: &Method, uri: &Uri) -> Option<String> {
        let chemin = uri.path().strip_prefix("/documents-test/")?;
        let (tenant, relatif) = chemin.strip_prefix("tenants/")?.split_once('/')?;
        let parametre = |nom: &str| {
            uri.query()?
                .split('&')
                .find_map(|paire| paire.strip_prefix(nom)?.strip_prefix('='))
        };
        let date =
            NaiveDateTime::parse_from_str(parametre("X-Amz-Date")?, "%Y%m%dT%H%M%SZ").ok()?;
        let horodatage = u64::try_from(date.and_utc().timestamp()).ok()?;
        let validite = parametre("X-Amz-Expires")?.parse().ok()?;
        let tenant: TenantId = tenant.parse().ok()?;
        let stockage = TenantStorage::new(self.config.clone());
        let attendue = if methode == Method::PUT {
            stockage.presign_put(tenant, relatif, validite, horodatage)
        } else {
            stockage.presign_get(tenant, relatif, validite, horodatage)
        }
        .ok()?;
        (attendue == format!("{}{uri}", self.config.endpoint())).then(|| chemin.to_string())
    }
}

async fn servir(
    State(faux): State<FauxS3>,
    methode: Method,
    uri: Uri,
    entetes: HeaderMap,
    corps: Bytes,
) -> Response {
    let Some(cle) = faux.signature_valide(&methode, &uri) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let texte = |nom| {
        entetes
            .get(nom)
            .and_then(|valeur| valeur.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    if methode == Method::PUT {
        let objet = Objet {
            contenu: corps.to_vec(),
            mime: texte(header::CONTENT_TYPE),
            disposition: texte(header::CONTENT_DISPOSITION),
        };
        faux.objets.lock().expect("verrou").insert(cle, objet);
        return StatusCode::OK.into_response();
    }
    let Some(objet) = faux.objet(&cle) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let total = objet.contenu.len();
    let presentation = [
        (header::CONTENT_TYPE, objet.mime),
        (header::CONTENT_DISPOSITION, objet.disposition),
    ];
    match texte(header::RANGE).strip_prefix("bytes=0-") {
        Some(_) if total == 0 => StatusCode::RANGE_NOT_SATISFIABLE.into_response(),
        Some(fin) => {
            let fin = fin.parse::<usize>().expect("borne").min(total - 1);
            (
                StatusCode::PARTIAL_CONTENT,
                [(header::CONTENT_RANGE, format!("bytes 0-{fin}/{total}"))],
                presentation,
                objet.contenu[..=fin].to_vec(),
            )
                .into_response()
        }
        None => (presentation, objet.contenu).into_response(),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Clamd {
    /// Répond selon le contenu.
    Normal,
    /// Refuse le flux, comme un `StreamMaxLength` trop bas.
    Sature,
    Muet,
}

/// Démarre un faux `clamd` et renvoie son adresse.
pub async fn demarrer_clamd(comportement: Clamd) -> String {
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let adresse = ecoute.local_addr().expect("adresse").to_string();
    tokio::spawn(async move {
        while let Ok((mut flux, _)) = ecoute.accept().await {
            tokio::spawn(async move {
                if comportement == Clamd::Muet {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    return;
                }
                let mut commande = [0u8; 10];
                flux.read_exact(&mut commande).await.expect("commande");
                assert_eq!(&commande, b"zINSTREAM\0");
                let mut contenu = Vec::new();
                loop {
                    let taille = flux.read_u32().await.expect("taille") as usize;
                    if taille == 0 {
                        break;
                    }
                    let mut bloc = vec![0; taille];
                    flux.read_exact(&mut bloc).await.expect("bloc");
                    contenu.extend_from_slice(&bloc);
                }
                let infecte = contenu
                    .windows(MARQUEUR_INFECTE.len())
                    .any(|fenetre| fenetre == MARQUEUR_INFECTE);
                let reponse: &[u8] = match comportement {
                    Clamd::Sature => b"INSTREAM size limit exceeded. ERROR\0",
                    _ if infecte => b"stream: Test.Fictif-1 FOUND\0",
                    _ => b"stream: OK\0",
                };
                flux.write_all(reponse).await.expect("réponse");
            });
        }
    });
    adresse
}
