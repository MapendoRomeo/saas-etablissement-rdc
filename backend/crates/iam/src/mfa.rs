//! Authentification multifacteur TOTP (US-02-08, FR-AUTH-006, UX-AUTH-03,
//! UX-AUTH-04, architecture § 7.2 et § 7.4).
//!
//! Ce module est volontairement pur (aucune I/O, aucun accès base) :
//! * génération et encodage Base32 (RFC 4648, sans remplissage) du secret
//!   TOTP (160 bits d'entropie, 32 caractères) ;
//! * calcul et vérification des codes TOTP (RFC 6238 : HMAC-SHA1, pas de
//!   30 secondes, 6 chiffres, fenêtre de tolérance ±1 pas soit 90 secondes) ;
//! * construction de l'URI `otpauth://totp/…` destinée au QR code et à la clé
//!   manuelle ;
//! * génération, normalisation et hachage SHA-256 des codes de secours à usage
//!   unique (affichés une seule fois, seuls leurs hachages sont stockés) ;
//! * chiffrement AES-256-GCM (via `ring`) du secret TOTP au repos, avec nonce
//!   aléatoire de 96 bits et clé dérivée de `AUTH_MFA_ENCRYPTION_KEY`.
//!
//! Le secret TOTP, les codes de secours et les codes TOTP ne sont jamais
//! journalisés.

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use sha1::{Digest, Sha1};
use uuid::Uuid;

use crate::invitation::hash_token;

/// Période TOTP en secondes (RFC 6238, valeurs recommandées).
pub const MFA_TOTP_PERIOD_SECONDS: i64 = 30;
/// Nombre de chiffres affichés par l'application d'authentification.
pub const MFA_TOTP_DIGITS: usize = 6;
/// Fenêtre de tolérance en pas de 30 secondes (±1 pas : code précédent,
/// courant ou suivant).
pub const MFA_TOTP_WINDOW: i64 = 1;
/// Taille du secret TOTP brut en octets (160 bits, RFC 4226 § 4).
pub const MFA_TOTP_SECRET_BYTES: usize = 20;
/// Nombre de codes de secours générés à l'activation.
pub const MFA_RECOVERY_CODE_COUNT: usize = 10;
/// Émetteur affiché par l'application d'authentification.
pub const MFA_ISSUER: &str = "Saas Etablissement RDC";

const ALPHABET_BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
/// 6 octets (48 bits) encodés en 10 caractères Base32.
const MFA_RECOVERY_CODE_BYTES: usize = 6;
const MFA_RECOVERY_CODE_LENGTH: usize = 10;
const VERSION_CHIFFREMENT: &str = "v1";
const PREFIXE_DERIVATION_CLE: &str = "saas-etablissement:mfa-encryption:v1:";
const LONGUEUR_MINIMALE_CLE_ENV: usize = 32;

/// Erreur de chiffrement ou déchiffrement du secret MFA (message générique
/// côté API, jamais le secret ni le chiffré).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MfaCryptoError {
    /// Clé de chiffrement invalide.
    CleInvalide,
    /// Source aléatoire système indisponible.
    Aleatoire,
    /// Format du secret chiffré non reconnu.
    Format,
    /// Chiffrement impossible.
    Chiffrement,
    /// Déchiffrement ou authentification du chiffré impossible.
    Dechiffrement,
}

impl std::fmt::Display for MfaCryptoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CleInvalide => write!(f, "clé de chiffrement MFA invalide"),
            Self::Aleatoire => write!(f, "générateur aléatoire système indisponible"),
            Self::Format => write!(f, "format du secret MFA chiffré invalide"),
            Self::Chiffrement => write!(f, "chiffrement du secret MFA impossible"),
            Self::Dechiffrement => write!(f, "déchiffrement du secret MFA impossible"),
        }
    }
}

impl std::error::Error for MfaCryptoError {}

/// Encode des octets en Base32 RFC 4648 (alphabet `A-Z2-7`, sans `=`).
pub fn encoder_base32(donnees: &[u8]) -> String {
    let mut sortie = String::with_capacity(donnees.len().div_ceil(5) * 8);
    let mut tampon: u32 = 0;
    let mut bits: u32 = 0;
    for &octet in donnees {
        tampon = (tampon << 8) | u32::from(octet);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            sortie.push(ALPHABET_BASE32[((tampon >> bits) & 0x1f) as usize] as char);
        }
        tampon &= if bits == 0 { 0 } else { (1 << bits) - 1 };
    }
    if bits > 0 {
        sortie.push(ALPHABET_BASE32[((tampon << (5 - bits)) & 0x1f) as usize] as char);
    }
    sortie
}

/// Décode une chaîne Base32 RFC 4648 (insensible à la casse, tolère espaces,
/// tirets et `=` de remplissage). Retourne `None` si un caractère est hors
/// alphabet ou si la chaîne est vide.
pub fn decoder_base32(entree: &str) -> Option<Vec<u8>> {
    let mut sortie = Vec::new();
    let mut tampon: u32 = 0;
    let mut bits: u32 = 0;
    let mut caracteres_valides = 0usize;
    for caractere in entree.chars() {
        if caractere == '=' || caractere == '-' || caractere.is_whitespace() {
            continue;
        }
        let majuscule = caractere.to_ascii_uppercase();
        let valeur = ALPHABET_BASE32
            .iter()
            .position(|octet| *octet as char == majuscule)? as u32;
        caracteres_valides += 1;
        tampon = (tampon << 5) | valeur;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            sortie.push(((tampon >> bits) & 0xff) as u8);
        }
        tampon &= if bits == 0 { 0 } else { (1 << bits) - 1 };
    }
    if caracteres_valides == 0 {
        return None;
    }
    Some(sortie)
}

fn octets_aleatoires<const N: usize>() -> [u8; N] {
    let mut octets = Vec::with_capacity(N.div_ceil(16) * 16);
    while octets.len() < N {
        octets.extend_from_slice(&Uuid::new_v4().into_bytes());
    }
    let mut sortie = [0u8; N];
    sortie.copy_from_slice(&octets[..N]);
    sortie
}

/// Génère un secret TOTP aléatoire (160 bits) encodé en Base32 (32 caractères).
pub fn generer_secret_totp() -> String {
    let octets = octets_aleatoires::<MFA_TOTP_SECRET_BYTES>();
    encoder_base32(&octets)
}

fn hmac_sha1(cle: &[u8], message: &[u8]) -> [u8; 20] {
    const BLOC: usize = 64;
    let mut cle_bloc = [0u8; BLOC];
    if cle.len() > BLOC {
        let hache = Sha1::digest(cle);
        cle_bloc[..20].copy_from_slice(&hache);
    } else {
        cle_bloc[..cle.len()].copy_from_slice(cle);
    }
    let mut ipad = [0x36u8; BLOC];
    let mut opad = [0x5cu8; BLOC];
    for index in 0..BLOC {
        ipad[index] ^= cle_bloc[index];
        opad[index] ^= cle_bloc[index];
    }
    let mut interne = Sha1::new();
    interne.update(ipad);
    interne.update(message);
    let digest_interne = interne.finalize();
    let mut externe = Sha1::new();
    externe.update(opad);
    externe.update(digest_interne);
    let digest_externe = externe.finalize();
    let mut sortie = [0u8; 20];
    sortie.copy_from_slice(&digest_externe);
    sortie
}

fn egalite_constante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        difference |= x ^ y;
    }
    difference == 0
}

/// Vérifie qu'une saisie a exactement le format d'un code TOTP (6 chiffres
/// ASCII, espaces de début et de fin retirés).
pub fn est_format_code_totp(code: &str) -> bool {
    let code = code.trim();
    code.len() == MFA_TOTP_DIGITS && code.bytes().all(|octet| octet.is_ascii_digit())
}

/// Calcule le code TOTP (6 chiffres) pour le secret Base32 et le pas de temps
/// donnés (RFC 6238, HMAC-SHA1, troncature dynamique RFC 4226 § 5.3).
pub fn generer_code_totp(secret_base32: &str, step: i64) -> Option<String> {
    if step < 0 {
        return None;
    }
    let cle = decoder_base32(secret_base32)?;
    if cle.is_empty() {
        return None;
    }
    let compteur = (step as u64).to_be_bytes();
    let hache = hmac_sha1(&cle, &compteur);
    let decalage = (hache[19] & 0x0f) as usize;
    let binaire = ((u32::from(hache[decalage]) & 0x7f) << 24)
        | (u32::from(hache[decalage + 1]) << 16)
        | (u32::from(hache[decalage + 2]) << 8)
        | u32::from(hache[decalage + 3]);
    let modulo = 10u32.pow(MFA_TOTP_DIGITS as u32);
    Some(format!(
        "{:0largeur$}",
        binaire % modulo,
        largeur = MFA_TOTP_DIGITS
    ))
}

/// Vérifie un code TOTP saisi à l'instant donné (secondes Unix) avec une
/// fenêtre de ±1 pas (codes précédent, courant ou suivant acceptés ; les codes
/// expirés au-delà sont refusés). Retourne le pas correspondant si valide.
pub fn verifier_code_totp(secret_base32: &str, code: &str, maintenant: i64) -> Option<i64> {
    let code = code.trim();
    if !est_format_code_totp(code) {
        return None;
    }
    let step_courant = maintenant.div_euclid(MFA_TOTP_PERIOD_SECONDS);
    for delta in -MFA_TOTP_WINDOW..=MFA_TOTP_WINDOW {
        let step = step_courant + delta;
        if step < 0 {
            continue;
        }
        if let Some(attendu) = generer_code_totp(secret_base32, step)
            && egalite_constante(attendu.as_bytes(), code.as_bytes())
        {
            return Some(step);
        }
    }
    None
}

/// Génère les codes de secours à usage unique (`XXXXX-XXXXX`, Base32,
/// 48 bits d'entropie chacun). Ils ne sont affichés qu'une seule fois ; seuls
/// leurs hachages SHA-256 sont stockés.
pub fn generer_codes_secours() -> Vec<String> {
    (0..MFA_RECOVERY_CODE_COUNT)
        .map(|_| {
            let octets = octets_aleatoires::<MFA_RECOVERY_CODE_BYTES>();
            let code = encoder_base32(&octets);
            debug_assert_eq!(code.len(), MFA_RECOVERY_CODE_LENGTH);
            format!("{}-{}", &code[..5], &code[5..])
        })
        .collect()
}

/// Normalise une saisie de code de secours (minuscules, espaces ou tirets
/// tolérés) en 10 caractères Base32 majuscules. Retourne `None` si le format
/// n'est pas celui d'un code de secours.
pub fn normaliser_code_secours(saisie: &str) -> Option<String> {
    let filtre: String = saisie
        .chars()
        .filter(|caractere| *caractere != '-' && !caractere.is_whitespace())
        .map(|caractere| caractere.to_ascii_uppercase())
        .collect();
    if filtre.chars().count() != MFA_RECOVERY_CODE_LENGTH {
        return None;
    }
    if !filtre
        .chars()
        .all(|caractere| ALPHABET_BASE32.contains(&(caractere as u8)))
    {
        return None;
    }
    Some(filtre)
}

/// Normalise puis hache (SHA-256 hexadécimal, 64 caractères) un code de
/// secours. Retourne `None` si le format est invalide.
pub fn hacher_code_secours(saisie: &str) -> Option<String> {
    let normalise = normaliser_code_secours(saisie)?;
    Some(hash_token(&normalise))
}

fn encoder_segment_uri(valeur: &str) -> String {
    let mut sortie = String::with_capacity(valeur.len());
    for &octet in valeur.as_bytes() {
        let caractere = octet as char;
        if caractere.is_ascii_alphanumeric() || matches!(caractere, '-' | '.' | '_' | '~') {
            sortie.push(caractere);
        } else {
            sortie.push_str(&format!("%{octet:02X}"));
        }
    }
    sortie
}

/// Construit l'URI `otpauth://totp/…` (RFC 6238 / Key Uri Format) encodée pour
/// le QR code et la clé manuelle. L'émetteur et le compte sont encodés en
/// pourcent ; le secret Base32 est transmis tel quel (alphabet sûr).
pub fn construire_uri_otpauth(emetteur: &str, compte: &str, secret_base32: &str) -> String {
    let emetteur_encode = encoder_segment_uri(emetteur);
    let compte_encode = encoder_segment_uri(compte);
    format!(
        "otpauth://totp/{emetteur_encode}:{compte_encode}?secret={secret_base32}\
         &issuer={emetteur_encode}&algorithm=SHA1&digits={MFA_TOTP_DIGITS}\
         &period={MFA_TOTP_PERIOD_SECONDS}"
    )
}

/// Dérive une clé AES-256 (32 octets) à partir de `AUTH_MFA_ENCRYPTION_KEY`
/// (au moins 32 caractères, valeur hors dépôt). La dérivation est un SHA-256
/// à domaine séparé : la clé brute n'est jamais stockée ni journalisée.
pub fn deriver_cle_mfa(secret_env: &str) -> Result<[u8; 32], MfaCryptoError> {
    let secret = secret_env.trim();
    if secret.len() < LONGUEUR_MINIMALE_CLE_ENV {
        return Err(MfaCryptoError::CleInvalide);
    }
    use sha2::{Digest as _, Sha256};
    let mut contexte = Sha256::new();
    contexte.update(PREFIXE_DERIVATION_CLE.as_bytes());
    contexte.update(secret.as_bytes());
    let digest = contexte.finalize();
    let mut cle = [0u8; 32];
    cle.copy_from_slice(&digest);
    Ok(cle)
}

/// Chiffre un secret TOTP (UTF-8) avec AES-256-GCM et un nonce aléatoire de
/// 96 bits. Format retourné : `v1:<nonce_hex>:<chiffré+tag_hex>`.
pub fn chiffrer_secret(cle: &[u8; 32], secret: &str) -> Result<String, MfaCryptoError> {
    let unbound = UnboundKey::new(&AES_256_GCM, cle).map_err(|_| MfaCryptoError::CleInvalide)?;
    let cle_aead = LessSafeKey::new(unbound);
    let mut nonce_octets = [0u8; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce_octets)
        .map_err(|_| MfaCryptoError::Aleatoire)?;
    let nonce = Nonce::assume_unique_for_key(nonce_octets);
    let mut en_place = secret.as_bytes().to_vec();
    cle_aead
        .seal_in_place_append_tag(nonce, Aad::empty(), &mut en_place)
        .map_err(|_| MfaCryptoError::Chiffrement)?;
    Ok(format!(
        "{VERSION_CHIFFREMENT}:{}:{}",
        hex::encode(nonce_octets),
        hex::encode(en_place)
    ))
}

/// Déchiffre un secret TOTP produit par [`chiffrer_secret`] et authentifie le
/// chiffré (AES-256-GCM). Toute altération ou mauvaise clé est refusée.
pub fn dechiffrer_secret(cle: &[u8; 32], chiffre: &str) -> Result<String, MfaCryptoError> {
    let mut parties = chiffre.split(':');
    let version = parties.next().ok_or(MfaCryptoError::Format)?;
    let nonce_hex = parties.next().ok_or(MfaCryptoError::Format)?;
    let chiffre_hex = parties.next().ok_or(MfaCryptoError::Format)?;
    if version != VERSION_CHIFFREMENT || parties.next().is_some() {
        return Err(MfaCryptoError::Format);
    }
    let nonce_vec = hex::decode(nonce_hex).map_err(|_| MfaCryptoError::Format)?;
    let nonce_octets: [u8; NONCE_LEN] = nonce_vec.try_into().map_err(|_| MfaCryptoError::Format)?;
    let mut en_place = hex::decode(chiffre_hex).map_err(|_| MfaCryptoError::Format)?;
    let unbound = UnboundKey::new(&AES_256_GCM, cle).map_err(|_| MfaCryptoError::CleInvalide)?;
    let cle_aead = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(nonce_octets);
    let clair = cle_aead
        .open_in_place(nonce, Aad::empty(), &mut en_place)
        .map_err(|_| MfaCryptoError::Dechiffrement)?;
    String::from_utf8(clair.to_vec()).map_err(|_| MfaCryptoError::Format)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_RFC: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    fn cle_de_test() -> [u8; 32] {
        deriver_cle_mfa("cle-mfa-de-test-uniquement-non-produite-0123456789")
            .expect("clé de test conforme")
    }

    #[test]
    fn base32_encode_et_decode_sont_inverses() {
        assert_eq!(encoder_base32(b"1234567890"), "GEZDGNBVGY3TQOJQ");
        assert_eq!(
            decoder_base32("GEZDGNBVGY3TQOJQ").expect("décodage"),
            b"1234567890"
        );
        assert_eq!(
            decoder_base32("gezd gnbv-gy3t qojq====").expect("tolérance casse/espaces"),
            b"1234567890"
        );
        for taille in [1usize, 5, 6, 20] {
            let octets = octets_aleatoires::<20>();
            let extrait = &octets[..taille];
            let encode = encoder_base32(extrait);
            let decode = decoder_base32(&encode).expect("décodage");
            assert!(
                decode.starts_with(extrait),
                "décodage cohérent pour {taille} octets"
            );
        }
        assert!(decoder_base32("").is_none());
        assert!(decoder_base32("!!!!").is_none());
    }

    #[test]
    fn totp_conforme_aux_vecteurs_rfc_6238_sha1() {
        // Vecteurs RFC 6238 § 4.2 (SHA-1), tronqués aux 6 derniers chiffres.
        let vecteurs = [
            (59_i64, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ];
        for (temps, attendu) in vecteurs {
            let step = temps / MFA_TOTP_PERIOD_SECONDS;
            let code = generer_code_totp(SECRET_RFC, step).expect("code TOTP");
            assert_eq!(code, attendu, "code TOTP à T={temps}");
            assert!(
                est_format_code_totp(&code),
                "format 6 chiffres pour T={temps}"
            );
        }
    }

    #[test]
    fn la_verification_accepte_la_fenetre_et_refuse_invalide_ou_expire() {
        let maintenant = 1_800_000_015_i64;
        let step_courant = maintenant / MFA_TOTP_PERIOD_SECONDS;
        let courant = generer_code_totp(SECRET_RFC, step_courant).expect("code");
        let precedent = generer_code_totp(SECRET_RFC, step_courant - 1).expect("code");
        let suivant = generer_code_totp(SECRET_RFC, step_courant + 1).expect("code");
        let expire = generer_code_totp(SECRET_RFC, step_courant - 2).expect("code");

        assert_eq!(
            verifier_code_totp(SECRET_RFC, &courant, maintenant),
            Some(step_courant)
        );
        assert_eq!(
            verifier_code_totp(SECRET_RFC, &precedent, maintenant),
            Some(step_courant - 1)
        );
        assert_eq!(
            verifier_code_totp(SECRET_RFC, &suivant, maintenant),
            Some(step_courant + 1)
        );
        assert_eq!(verifier_code_totp(SECRET_RFC, &expire, maintenant), None);
        assert_eq!(verifier_code_totp(SECRET_RFC, "000000", maintenant), None);
        assert_eq!(verifier_code_totp(SECRET_RFC, "12345", maintenant), None);
        assert_eq!(verifier_code_totp(SECRET_RFC, "abcdef", maintenant), None);
        assert_eq!(verifier_code_totp(SECRET_RFC, "", maintenant), None);
        assert_eq!(verifier_code_totp("", &courant, maintenant), None);
    }

    #[test]
    fn le_secret_et_les_codes_de_secours_sont_aleatoires_et_formates() {
        let secret = generer_secret_totp();
        assert_eq!(secret.len(), 32);
        assert!(
            secret
                .chars()
                .all(|caractere| ALPHABET_BASE32.contains(&(caractere as u8)))
        );
        assert_ne!(secret, generer_secret_totp());
        let octets = decoder_base32(&secret).expect("secret décodable");
        assert_eq!(octets.len(), MFA_TOTP_SECRET_BYTES);

        let codes = generer_codes_secours();
        assert_eq!(codes.len(), MFA_RECOVERY_CODE_COUNT);
        let mut uniques = std::collections::BTreeSet::new();
        for code in &codes {
            assert_eq!(code.len(), 11, "format XXXXX-XXXXX : {code}");
            assert_eq!(code.chars().filter(|c| *c == '-').count(), 1);
            let normalise = normaliser_code_secours(code).expect("code normalisable");
            assert_eq!(normalise.len(), 10);
            assert!(uniques.insert(normalise.clone()));
        }
        let autre = generer_codes_secours();
        assert_ne!(codes, autre);
    }

    #[test]
    fn le_code_de_secours_est_normalise_et_hache() {
        let code = generer_codes_secours().remove(0);
        let normalise = normaliser_code_secours(&code).expect("normalisation");
        let hache = hacher_code_secours(&code).expect("hachage");
        assert_eq!(hache.len(), 64);
        assert_eq!(hache, hash_token(&normalise));
        assert_ne!(hache, normalise);
        let variante = format!("  {} ", code.to_lowercase().replace('-', " "));
        assert_eq!(
            hacher_code_secours(&variante).as_deref(),
            Some(hache.as_str())
        );
        assert!(hacher_code_secours("court").is_none());
        assert!(hacher_code_secours("ABCDE-FGHI0").is_none());
    }

    #[test]
    fn l_uri_otpauth_est_complete_et_encodee() {
        let uri = construire_uri_otpauth(MFA_ISSUER, "user+test@example.rdc", "JBSWY3DPEHPK3PXP");
        assert!(
            uri.starts_with("otpauth://totp/Saas%20Etablissement%20RDC:user%2Btest%40example.rdc?")
        );
        assert!(uri.contains("secret=JBSWY3DPEHPK3PXP"));
        assert!(uri.contains("issuer=Saas%20Etablissement%20RDC"));
        assert!(uri.contains("algorithm=SHA1"));
        assert!(uri.contains("digits=6"));
        assert!(uri.contains("period=30"));
    }

    #[test]
    fn le_secret_est_chiffre_avec_aes_256_gcm_et_authentifie() {
        let cle = cle_de_test();
        let secret = generer_secret_totp();
        let chiffre = chiffrer_secret(&cle, &secret).expect("chiffrement");
        assert!(chiffre.starts_with("v1:"));
        assert!(!chiffre.contains(&secret));
        assert_eq!(
            dechiffrer_secret(&cle, &chiffre).expect("déchiffrement"),
            secret
        );

        // Nonce aléatoire : deux chiffrements du même secret diffèrent.
        let autre = chiffrer_secret(&cle, &secret).expect("chiffrement");
        assert_ne!(chiffre, autre);

        // Mauvaise clé refusée.
        let autre_cle =
            deriver_cle_mfa("autre-cle-mfa-de-test-non-produite-9876543210").expect("clé");
        assert_eq!(
            dechiffrer_secret(&autre_cle, &chiffre),
            Err(MfaCryptoError::Dechiffrement)
        );

        // Chiffré altéré refusé (authentification GCM).
        let mut parties: Vec<String> = chiffre.split(':').map(str::to_string).collect();
        let mut octets = hex::decode(&parties[2]).expect("hex");
        octets[0] ^= 0x01;
        parties[2] = hex::encode(octets);
        let altere = parties.join(":");
        assert_eq!(
            dechiffrer_secret(&cle, &altere),
            Err(MfaCryptoError::Dechiffrement)
        );

        // Format invalide refusé.
        assert_eq!(
            dechiffrer_secret(&cle, "v2:00:00"),
            Err(MfaCryptoError::Format)
        );
        assert_eq!(
            dechiffrer_secret(&cle, "pas-un-chiffre"),
            Err(MfaCryptoError::Format)
        );
    }

    #[test]
    fn la_cle_mfa_exige_au_moins_32_caracteres() {
        assert_eq!(
            deriver_cle_mfa("trop-court"),
            Err(MfaCryptoError::CleInvalide)
        );
        assert_eq!(deriver_cle_mfa("   "), Err(MfaCryptoError::CleInvalide));
        let cle = deriver_cle_mfa("0123456789abcdef0123456789abcdef").expect("clé");
        let autre = deriver_cle_mfa("0123456789abcdef0123456789abcdeF").expect("clé");
        assert_ne!(cle, autre);
    }
}
