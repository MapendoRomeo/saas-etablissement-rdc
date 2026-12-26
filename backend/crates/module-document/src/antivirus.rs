//! Analyse antivirus par `clamd` (ClamAV), protocole `INSTREAM` sur TCP.
//!
//! Le Product Owner n'a pas choisi de fournisseur : l'adaptateur sert dès que
//! `CLAMAV_ADDR` (`hôte:port`) est défini. Sans lui, aucun document n'est
//! déclaré sain : il reste en attente et ne se télécharge pas.
//!
//! `clamd` ne chiffre ni n'authentifie : l'adresse doit rester sur le réseau
//! privé du worker.

use std::fmt;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const DELAI_CONNEXION: Duration = Duration::from_secs(5);
const DELAI_ANALYSE: Duration = Duration::from_secs(120);
const TAILLE_BLOC: usize = 64 * 1024;
const REPONSE_MAX: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Sain,
    /// Nom de la signature reconnue.
    Infecte(String),
}

/// L'analyse n'a pas abouti : ne dit rien du fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurAnalyse(pub String);

impl fmt::Display for ErreurAnalyse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "analyse antivirus impossible : {}", self.0)
    }
}

impl std::error::Error for ErreurAnalyse {}

#[derive(Debug, Clone)]
pub struct Analyseur {
    adresse: String,
    delai: Duration,
}

impl Analyseur {
    pub fn nouveau(adresse: &str) -> Result<Self, ErreurAnalyse> {
        let adresse = adresse.trim();
        let valide = adresse.rsplit_once(':').is_some_and(|(hote, port)| {
            !hote.is_empty()
                && !hote.contains(['/', ' ', '@'])
                && port.parse::<u16>().is_ok_and(|port| port > 0)
        });
        if !valide {
            return Err(ErreurAnalyse(
                "CLAMAV_ADDR doit avoir la forme hôte:port".to_string(),
            ));
        }
        Ok(Self {
            adresse: adresse.to_string(),
            delai: DELAI_ANALYSE,
        })
    }

    pub fn avec_delai(mut self, delai: Duration) -> Self {
        self.delai = delai;
        self
    }

    pub fn depuis_env() -> Option<Self> {
        let adresse = std::env::var("CLAMAV_ADDR")
            .ok()
            .filter(|valeur| !valeur.trim().is_empty());
        let Some(adresse) = adresse else {
            tracing::warn!("CLAMAV_ADDR absent : les documents déposés restent en attente");
            return None;
        };
        Self::nouveau(&adresse)
            .inspect_err(|erreur| tracing::error!(%erreur, "documents_analyseur_invalide"))
            .ok()
    }

    pub async fn analyser(&self, contenu: &[u8]) -> Result<Verdict, ErreurAnalyse> {
        let mut flux = timeout(DELAI_CONNEXION, TcpStream::connect(&self.adresse))
            .await
            .map_err(|_| ErreurAnalyse("connexion trop longue".to_string()))?
            .map_err(|_| ErreurAnalyse("analyseur injoignable".to_string()))?;
        timeout(self.delai, dialoguer(&mut flux, contenu))
            .await
            .map_err(|_| ErreurAnalyse("délai dépassé".to_string()))?
    }
}

async fn dialoguer(flux: &mut TcpStream, contenu: &[u8]) -> Result<Verdict, ErreurAnalyse> {
    let interrompu = |_| ErreurAnalyse("échange interrompu".to_string());
    // `clamd` peut répondre (limite de taille) avant la fin de l'envoi : une
    // écriture refusée n'empêche pas de lire sa réponse.
    let envoi = envoyer(flux, contenu).await;
    let mut reponse = Vec::new();
    let lecture = flux.take(REPONSE_MAX).read_to_end(&mut reponse).await;
    if reponse.is_empty() {
        envoi.map_err(interrompu)?;
        lecture.map_err(interrompu)?;
    }
    interpreter(&reponse)
}

async fn envoyer(flux: &mut TcpStream, contenu: &[u8]) -> std::io::Result<()> {
    flux.write_all(b"zINSTREAM\0").await?;
    for bloc in contenu.chunks(TAILLE_BLOC) {
        // Un bloc fait au plus 64 Kio.
        flux.write_u32(bloc.len() as u32).await?;
        flux.write_all(bloc).await?;
    }
    flux.write_u32(0).await?;
    flux.flush().await
}

/// Seule la réponse exacte `stream: OK` vaut « sain ».
fn interpreter(reponse: &[u8]) -> Result<Verdict, ErreurAnalyse> {
    let texte = String::from_utf8_lossy(reponse);
    let texte = texte.trim_end_matches(['\0', '\n', '\r']).trim();
    if texte == "stream: OK" {
        return Ok(Verdict::Sain);
    }
    if let Some(signature) = texte
        .strip_prefix("stream: ")
        .and_then(|reste| reste.strip_suffix(" FOUND"))
    {
        let signature = signature
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .take(120)
            .collect();
        return Ok(Verdict::Infecte(signature));
    }
    Err(ErreurAnalyse(if texte.contains("size limit exceeded") {
        "fichier au-delà de la limite StreamMaxLength de clamd".to_string()
    } else {
        "réponse inattendue de clamd".to_string()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seule_une_reponse_ok_exacte_declare_un_fichier_sain() {
        assert_eq!(interpreter(b"stream: OK\0"), Ok(Verdict::Sain));
        assert_eq!(
            interpreter(b"stream: Win.Test.Fictif-1 FOUND\0"),
            Ok(Verdict::Infecte("Win.Test.Fictif-1".to_string()))
        );
        for douteuse in [
            &b""[..],
            b"OK",
            b"stream: OK FOUND? OK",
            b"stream: NOT OK",
            b"INSTREAM size limit exceeded. ERROR\0",
            b"stream: Can't allocate memory ERROR\0",
        ] {
            assert!(interpreter(douteuse).is_err(), "{douteuse:?}");
        }
    }

    #[test]
    fn une_adresse_sans_port_ou_avec_schema_est_refusee() {
        assert!(Analyseur::nouveau("clamav:3310").is_ok());
        for adresse in [
            "",
            "clamav",
            "clamav:0",
            ":3310",
            "tcp://clamav:3310",
            "clamav:99999",
        ] {
            assert!(Analyseur::nouveau(adresse).is_err(), "{adresse}");
        }
    }
}
