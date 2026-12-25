//! `GET|PUT|DELETE /school/images/{logo|signature}` (US-06-01) : ce que l'école
//! imprime en tête et en bas de ses documents.
//!
//! Une image enregistrée ne change jamais : un bulletin ou un reçu déjà émis
//! cite la sienne. En changer en ajoute une autre et déplace la référence.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use edition::ErreurImage;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::ecole;
use crate::saisie::Saisie;

/// Une image plus lourde alourdirait d'autant chaque reçu envoyé à une famille.
const OCTETS_MAX: usize = 512 * 1024;
const COTE_MAX: u32 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Genre {
    Logo,
    Signature,
}

impl Genre {
    fn lire(code: &str) -> Result<Self, ErreurApi> {
        match code {
            "logo" => Ok(Self::Logo),
            "signature" => Ok(Self::Signature),
            _ => Err(ErreurApi::introuvable("Image introuvable.")),
        }
    }

    const fn code(self) -> &'static str {
        match self {
            Self::Logo => "logo",
            Self::Signature => "signature",
        }
    }

    const fn action(self) -> &'static str {
        match self {
            Self::Logo => "school.logo_updated",
            Self::Signature => "school.signature_updated",
        }
    }
}

/// Fichier reçu, reconnu par ses octets.
#[derive(Debug, PartialEq, Eq)]
struct Fichier {
    octets: Vec<u8>,
    empreinte: String,
    type_mime: &'static str,
    largeur: u32,
    hauteur: u32,
}

impl Fichier {
    fn lire(base64: &str) -> Result<Self, String> {
        const ILLISIBLE: &str =
            "Ce fichier est abîmé. Enregistrez l'image à nouveau, en PNG ou en JPEG.";
        let octets = STANDARD.decode(base64).map_err(|_| ILLISIBLE)?;
        if octets.is_empty() {
            return Err("Choisissez une image.".into());
        }
        if octets.len() > OCTETS_MAX {
            return Err(format!(
                "Cette image pèse {} Ko : 512 Ko au plus. Réduisez-la, puis renvoyez-la.",
                octets.len().div_ceil(1024)
            ));
        }
        let (type_mime, largeur, hauteur) =
            entete(&octets).ok_or("Choisissez une image PNG ou JPEG, non abîmée.")?;
        if largeur > COTE_MAX || hauteur > COTE_MAX {
            return Err(format!(
                "Cette image mesure {largeur} × {hauteur} pixels : {COTE_MAX} au plus de chaque \
                 côté."
            ));
        }
        // La même lecture qu'à l'impression : une image acceptée s'imprimera.
        match edition::Image::lire(&octets) {
            Ok(_) => {
                let octets = if type_mime == "image/jpeg" {
                    sans_metadonnees(&octets)
                } else {
                    octets
                };
                Ok(Self {
                    empreinte: hex::encode(Sha256::digest(&octets)),
                    octets,
                    type_mime,
                    largeur,
                    hauteur,
                })
            }
            Err(ErreurImage::CouleursNonGerees) => Err(
                "Ce JPEG est en couleurs d'imprimerie. Enregistrez-le en RVB, ou en PNG.".into(),
            ),
            Err(_) => Err(ILLISIBLE.into()),
        }
    }
}

/// Type, largeur et hauteur lus dans l'en-tête, avant de décoder quoi que ce
/// soit : le nom et le type annoncés par le navigateur ne prouvent rien.
fn entete(octets: &[u8]) -> Option<(&'static str, u32, u32)> {
    let nombre = |position: usize, taille: usize| {
        let brut = octets.get(position..position + taille)?;
        Some(
            brut.iter()
                .fold(0, |valeur, octet| valeur << 8 | u32::from(*octet)),
        )
    };
    if octets.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(("image/png", nombre(16, 4)?, nombre(20, 4)?));
    }
    if !octets.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let apres = |debut: usize, marque: u8| {
        let mut paires = octets.get(debut..)?.windows(2);
        Some(debut + paires.position(|paire| paire == [0xFF, marque])?)
    };
    let mut position = 2;
    loop {
        let segment = octets.get(position..position + 2)?;
        match (segment[0], segment[1]) {
            (0xFF, 0xFF) => position += 1,
            // Sans perte, arithmétique ou sur 12 bits : ni un navigateur ni un
            // lecteur PDF n'affiche ces JPEG, le document aurait un trou.
            (0xFF, 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) => return None,
            (0xFF, 0xC0..=0xC2) if nombre(position + 4, 1)? != 8 => return None,
            (0xFF, 0xC0..=0xC2) => {
                // Des pixels, puis la marque de fin : elle manque à un envoi
                // coupé, et les pixels ne peuvent pas l'imiter.
                apres(apres(position, 0xDA)?, 0xD9)?;
                return Some((
                    "image/jpeg",
                    nombre(position + 7, 2)?,
                    nombre(position + 5, 2)?,
                ));
            }
            (0xFF, _) => position += 2 + usize::try_from(nombre(position + 2, 2)?).ok()?.max(2),
            _ => return None,
        }
    }
}

/// Retire d'un JPEG le lieu, l'appareil et la vignette de la prise de vue. Un
/// document l'incorpore tel quel : une signature photographiée à la maison
/// donnerait cette adresse à chaque famille.
fn sans_metadonnees(octets: &[u8]) -> Vec<u8> {
    let mut garde = octets[..2].to_vec();
    let mut position = 2;
    while let Some(&[0xFF, marque, haut, bas]) = octets.get(position..position + 4) {
        let taille = usize::from(u16::from_be_bytes([haut, bas]));
        let fin = match marque {
            // Les pixels commencent : tout le reste est l'image.
            0xDA => break,
            0xFF => position + 1,
            _ => (position + 2 + taille.max(2)).min(octets.len()),
        };
        // Exif et XMP, légende Photoshop, commentaire.
        if !matches!(marque, 0xE1 | 0xED | 0xFE | 0xFF) {
            garde.extend_from_slice(&octets[position..fin]);
        }
        position = fin;
    }
    garde.extend_from_slice(&octets[position..]);
    garde
}

/// Image en place, telle qu'elle est écrite dans l'audit : jamais ses octets.
#[derive(Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
struct EnPlace {
    image_id: Uuid,
    sha256: String,
    mime_type: String,
    width: i32,
    height: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    signatory_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    signatory_title: Option<String>,
}

async fn en_place(op: &mut Operation<'_>, genre: Genre) -> Result<Option<EnPlace>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT i.id AS image_id, i.sha256, i.mime_type, i.width, i.height,
                CASE i.kind WHEN 'signature' THEN s.signatory_name END AS signatory_name,
                CASE i.kind WHEN 'signature' THEN s.signatory_title END AS signatory_title
         FROM schools s
         JOIN school_images i ON i.tenant_id = s.tenant_id
          AND i.id = CASE $2 WHEN 'logo' THEN s.logo_image_id ELSE s.signature_image_id END
         WHERE s.tenant_id = $1",
    )
    .bind(tenant_id)
    .bind(genre.code())
    .fetch_optional(&mut **op)
    .await?)
}

/// Verrouille la fiche de l'école : deux envois simultanés s'enchaînent, et
/// l'audit garde le bon « avant ».
async fn verrouiller(op: &mut Operation<'_>) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ecole: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM schools WHERE tenant_id = $1 FOR UPDATE")
            .bind(tenant_id)
            .fetch_optional(&mut **op)
            .await?;
    ecole.ok_or_else(|| {
        ErreurApi::conflit(
            "SCHOOL_IDENTITY_MISSING",
            "Enregistrez d'abord l'identité de l'école, puis ajoutez son logo et sa signature.",
        )
    })
}

/// Image de l'école, `204` tant qu'elle n'en a pas : la barre latérale la
/// demande à chaque ouverture, et ne pas avoir de logo n'est pas une erreur.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(genre): Path<String>,
    entetes: HeaderMap,
) -> Resultat {
    let genre = Genre::lire(&genre)?;
    let mut op = acteur.ouvrir_membre(&etat).await?;
    // Le logo est à la vue de tous. Une signature sans son document ne sert
    // qu'à qui règle l'école : ni un élève ni un parent n'a à la télécharger.
    if genre == Genre::Signature {
        op.exiger("tenant.settings.read")?;
    }
    let connues = entetes
        .get(header::IF_NONE_MATCH)
        .and_then(|valeur| valeur.to_str().ok())
        .unwrap_or_default();
    let image: Option<(String, String, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT i.mime_type, i.sha256, CASE WHEN strpos($3, i.sha256) = 0 THEN i.content END
         FROM schools s
         JOIN school_images i ON i.tenant_id = s.tenant_id
          AND i.id = CASE $2 WHEN 'logo' THEN s.logo_image_id ELSE s.signature_image_id END
         WHERE s.tenant_id = $1",
    )
    .bind(acteur.tenant_id())
    .bind(genre.code())
    .bind(connues)
    .fetch_optional(&mut *op)
    .await?;
    op.valider().await?;
    let Some((type_mime, empreinte, contenu)) = image else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let communs = [
        (header::ETAG, format!("\"{empreinte}\"")),
        // Revérifiée à chaque lecture : un nouveau logo doit se voir aussitôt.
        (header::CACHE_CONTROL, "private, no-cache".to_string()),
    ];
    Ok(match contenu {
        Some(contenu) => (communs, [(header::CONTENT_TYPE, type_mime)], contenu).into_response(),
        None => (StatusCode::NOT_MODIFIED, communs).into_response(),
    })
}

#[derive(Debug, Deserialize)]
pub struct SaisieImage {
    /// Absent : l'image en place reste, pour ne corriger que le signataire.
    content_base64: Option<String>,
    signatory_name: Option<String>,
    signatory_title: Option<String>,
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(genre): Path<String>,
    Corps(corps): Corps<SaisieImage>,
) -> Resultat {
    let genre = Genre::lire(&genre)?;
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    let ecole_id = verrouiller(&mut op).await?;
    let avant = en_place(&mut op, genre).await?;

    let mut saisie = Saisie::default();
    let mut fichier = None;
    match corps.content_base64.as_deref().map(Fichier::lire) {
        Some(Ok(lu)) => fichier = Some(lu),
        Some(Err(motif)) => saisie.refuser("content_base64", motif),
        None if genre == Genre::Signature && avant.is_some() => {}
        None => saisie.refuser("content_base64", "Choisissez une image."),
    }
    let signataire = (genre == Genre::Signature).then(|| {
        let nom = corps.signatory_name.as_deref().unwrap_or_default();
        let titre = corps.signatory_title.as_deref().unwrap_or_default();
        (
            saisie.texte("signatory_name", nom, 120, "Indiquez qui signe."),
            saisie.texte("signatory_title", titre, 80, "Indiquez sa fonction."),
        )
    });
    saisie.conclure()?;

    let id = match (&avant, &fichier) {
        (Some(image), None) => image.image_id,
        // Le même fichier renvoyé n'ajoute rien.
        (Some(image), Some(fichier)) if image.sha256 == fichier.empreinte => image.image_id,
        (_, Some(fichier)) => inserer(&mut op, genre, fichier).await?,
        (None, None) => return Err(ErreurApi::introuvable("Image introuvable.")),
    };
    let designation = match &signataire {
        None => sqlx::query(
            "UPDATE schools SET logo_image_id = $2, updated_at = now() WHERE tenant_id = $1",
        )
        .bind(acteur.tenant_id())
        .bind(id),
        Some((nom, titre)) => sqlx::query(
            "UPDATE schools
             SET signature_image_id = $2, signatory_name = $3, signatory_title = $4,
                 updated_at = now()
             WHERE tenant_id = $1",
        )
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(nom)
        .bind(titre),
    };
    designation.execute(&mut *op).await?;

    let apres = en_place(&mut op, genre).await?;
    if avant != apres {
        op.auditer(
            genre.action(),
            "school",
            Some(ecole_id),
            avant.map(|image| json!(image)).as_ref(),
            apres.map(|image| json!(image)).as_ref(),
        )
        .await?;
    }
    let ecole = ecole::charger(&mut op).await?;
    op.valider().await?;
    Ok(Json(ecole).into_response())
}

async fn inserer(
    op: &mut Operation<'_>,
    genre: Genre,
    fichier: &Fichier,
) -> Result<Uuid, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "INSERT INTO school_images
             (id, tenant_id, kind, mime_type, content, sha256, width, height, uploaded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(genre.code())
    .bind(fichier.type_mime)
    .bind(&fichier.octets)
    .bind(&fichier.empreinte)
    .bind(i64::from(fichier.largeur))
    .bind(i64::from(fichier.hauteur))
    .bind(user_id)
    .fetch_one(&mut **op)
    .await?)
}

/// Retire l'image des prochains documents ; ceux déjà émis gardent la leur.
pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(genre): Path<String>,
) -> Resultat {
    let genre = Genre::lire(&genre)?;
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    let ecole_id = verrouiller(&mut op).await?;
    if let Some(avant) = en_place(&mut op, genre).await? {
        sqlx::query(match genre {
            Genre::Logo => {
                "UPDATE schools SET logo_image_id = NULL, updated_at = now() WHERE tenant_id = $1"
            }
            Genre::Signature => {
                "UPDATE schools
                 SET signature_image_id = NULL, signatory_name = NULL, signatory_title = NULL,
                     updated_at = now()
                 WHERE tenant_id = $1"
            }
        })
        .bind(acteur.tenant_id())
        .execute(&mut *op)
        .await?;
        op.auditer(
            genre.action(),
            "school",
            Some(ecole_id),
            Some(&json!(avant)),
            None,
        )
        .await?;
    }
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Squelette d'un JPEG : une table d'abord, puis la trame, les pixels et la
    /// fin.
    fn jpeg(largeur: u16, hauteur: u16, canaux: u8) -> Vec<u8> {
        let mut octets = vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x04, 0xFF, 0xD9];
        octets.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        octets.extend(hauteur.to_be_bytes());
        octets.extend(largeur.to_be_bytes());
        octets.extend([canaux, 0x01, 0x11, 0x00]);
        octets.extend([0xFF, 0xDA, 0x00, 0x02, 0x2A, 0xFF, 0xD9]);
        octets
    }

    fn refus(octets: &[u8]) -> String {
        Fichier::lire(&STANDARD.encode(octets)).expect_err("refus attendu")
    }

    #[test]
    fn une_image_se_reconnait_a_ses_octets() {
        let fichier = Fichier::lire(&STANDARD.encode(jpeg(640, 480, 3))).expect("JPEG");
        assert_eq!(
            (fichier.type_mime, fichier.largeur, fichier.hauteur),
            ("image/jpeg", 640, 480)
        );
        assert!(refus(b"<svg xmlns='http://www.w3.org/2000/svg'/>").contains("PNG ou JPEG"));
        assert!(refus(b"").contains("Choisissez une image"));
        assert!(Fichier::lire("pas du base64 !").is_err());
    }

    #[test]
    fn le_lieu_de_la_prise_de_vue_ne_part_pas_avec_l_image() {
        let mut photo = jpeg(64, 64, 3);
        photo.splice(2..2, *b"\xFF\xE1\x00\x0BExif\0GPS!");
        let fichier = Fichier::lire(&STANDARD.encode(&photo)).expect("JPEG");
        assert_eq!(fichier.octets, jpeg(64, 64, 3));
    }

    #[test]
    fn une_image_trop_lourde_trop_grande_ou_abimee_dit_pourquoi() {
        assert!(refus(&vec![0; OCTETS_MAX + 1]).contains("513 Ko"));
        assert!(refus(&jpeg(2_001, 10, 3)).contains("2001 × 10 pixels"));
        assert!(refus(&jpeg(64, 64, 4)).contains("RVB"));
        // Coupé pendant l'envoi : la marque de fin d'une table ne compte pas.
        let coupe = jpeg(64, 64, 3);
        assert!(refus(&coupe[..coupe.len() - 2]).contains("abîmée"));
        // Un en-tête juste, mais rien qu'un lecteur PDF sache afficher.
        let changer = |rang: usize, octet: u8| {
            let mut fichier = jpeg(64, 64, 3);
            fichier[rang] = octet;
            refus(&fichier)
        };
        assert!(changer(9, 0xC3).contains("PNG ou JPEG"), "sans perte");
        assert!(changer(9, 0xC9).contains("PNG ou JPEG"), "arithmétique");
        assert!(changer(12, 12).contains("PNG ou JPEG"), "12 bits");
        assert!(changer(22, 0xD9).contains("PNG ou JPEG"), "aucun pixel");
        // Un PNG dont seul l'en-tête est juste.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 0, 8, 0, 0, 0, 8, 8, 2, 0, 0, 0]);
        assert!(refus(&png).contains("abîmé"));
    }
}
