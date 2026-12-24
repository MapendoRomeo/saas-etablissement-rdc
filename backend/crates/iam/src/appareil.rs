//! Identification de l'appareil d'une session (US-02-06, FR-AUTH-003,
//! UX-AUTH-08) : normalisation de l'agent utilisateur, extraction de
//! l'adresse IP cliente depuis les en-têtes de proxy et libellé lisible
//! (« appareil ») dérivé de l'agent.
//!
//! Module pur (aucune I/O) : les valeurs sont bornées avant stockage
//! (`sessions.user_agent` limité à 512 caractères) et l'adresse IP n'est
//! retenue que si elle est syntaxiquement valide (IPv4 ou IPv6), afin qu'une
//! valeur hôte ou un en-tête forgé ne fasse jamais échouer la création de
//! session.

use std::net::IpAddr;

/// Longueur maximale de l'agent utilisateur conservé (colonne
/// `sessions.user_agent` et contrainte `sessions_user_agent_longueur_check`).
pub const LONGUEUR_MAX_AGENT: usize = 512;

/// Normalise un en-tête `User-Agent` : caractères de contrôle remplacés par
/// des espaces, espaces compactés, contenu tronqué à [`LONGUEUR_MAX_AGENT`]
/// caractères (sans couper un caractère multi-octets). Retourne `None` si le
/// résultat est vide.
pub fn normaliser_agent(brut: Option<&str>) -> Option<String> {
    let brut = brut?;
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
    if compact.is_empty() {
        return None;
    }
    let tronque: String = compact.chars().take(LONGUEUR_MAX_AGENT).collect();
    let tronque = tronque.trim_end().to_string();
    if tronque.is_empty() {
        None
    } else {
        Some(tronque)
    }
}

/// Extrait l'adresse IP cliente depuis `X-Forwarded-For` (première entrée
/// valide de la liste séparée par des virgules) ou, à défaut, `X-Real-IP`.
/// Toute valeur qui n'est pas une adresse IPv4/IPv6 valide est ignorée.
pub fn extraire_ip_client(
    x_forwarded_for: Option<&str>,
    x_real_ip: Option<&str>,
) -> Option<String> {
    let depuis_xff = x_forwarded_for.and_then(|valeur| {
        valeur
            .split(',')
            .map(str::trim)
            .find_map(|element| element.parse::<IpAddr>().ok())
    });
    depuis_xff
        .or_else(|| x_real_ip.and_then(|valeur| valeur.trim().parse::<IpAddr>().ok()))
        .map(|adresse| adresse.to_string())
}

/// Libellé court et lisible de l'appareil, dérivé de l'agent utilisateur
/// (ex. « Chrome · Windows », « Safari · iOS »). Retourne « Appareil
/// inconnu » lorsqu'aucun agent exploitable n'est disponible.
pub fn libelle_appareil(agent: Option<&str>) -> String {
    let Some(agent) = agent.map(str::trim).filter(|valeur| !valeur.is_empty()) else {
        return "Appareil inconnu".to_string();
    };
    let minuscule = agent.to_ascii_lowercase();

    let navigateur = if minuscule.starts_with("saasetablissement/") {
        // Agent des applications natives Android et iOS du produit.
        "Application"
    } else if minuscule.contains("edg/") || minuscule.contains("edgios") {
        "Edge"
    } else if minuscule.contains("opr/") || minuscule.contains("opera") {
        "Opera"
    } else if minuscule.contains("firefox/") || minuscule.contains("fxios") {
        "Firefox"
    } else if minuscule.contains("chrome/") || minuscule.contains("crios") {
        "Chrome"
    } else if minuscule.contains("safari/") {
        "Safari"
    } else if minuscule.contains("curl/")
        || minuscule.contains("python")
        || minuscule.contains("okhttp")
    {
        "Client HTTP"
    } else {
        "Navigateur"
    };

    let systeme = if minuscule.contains("android") {
        "Android"
    } else if minuscule.contains("iphone")
        || minuscule.contains("ipad")
        || minuscule.contains("ios")
    {
        "iOS"
    } else if minuscule.contains("windows") {
        "Windows"
    } else if minuscule.contains("mac os") || minuscule.contains("macintosh") {
        "macOS"
    } else if minuscule.contains("linux") {
        "Linux"
    } else {
        ""
    };

    if systeme.is_empty() {
        navigateur.to_string()
    } else {
        format!("{navigateur} · {systeme}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_agent_est_compacte_borne_et_sans_caracteres_de_controle() {
        assert_eq!(normaliser_agent(None), None);
        assert_eq!(normaliser_agent(Some("   ")), None);
        assert_eq!(
            normaliser_agent(Some("Mozilla/5.0\r\n  (Windows NT 10.0)\tChrome/131.0")),
            Some("Mozilla/5.0 (Windows NT 10.0) Chrome/131.0".to_string())
        );

        let long = format!("Agent/{}", "x".repeat(1000));
        let tronque = normaliser_agent(Some(&long)).expect("agent non vide");
        assert_eq!(tronque.chars().count(), LONGUEUR_MAX_AGENT);

        // Caractère multi-octets à la frontière de la troncature : pas de panique.
        let multi = "é".repeat(600);
        let tronque_multi = normaliser_agent(Some(&multi)).expect("agent non vide");
        assert_eq!(tronque_multi.chars().count(), LONGUEUR_MAX_AGENT);
    }

    #[test]
    fn l_adresse_ip_est_validee_et_extraite_du_proxy() {
        assert_eq!(
            extraire_ip_client(Some("203.0.113.7, 10.0.0.1"), None),
            Some("203.0.113.7".to_string())
        );
        assert_eq!(
            extraire_ip_client(Some("hote-inconnu, 198.51.100.23"), None),
            Some("198.51.100.23".to_string())
        );
        assert_eq!(
            extraire_ip_client(None, Some("192.0.2.50")),
            Some("192.0.2.50".to_string())
        );
        assert_eq!(
            extraire_ip_client(Some("2001:db8::1"), None),
            Some("2001:db8::1".to_string())
        );
        assert_eq!(
            extraire_ip_client(Some("pas-une-ip"), Some("aussi-invalide")),
            None
        );
        assert_eq!(extraire_ip_client(None, None), None);
    }

    #[test]
    fn le_libelle_appareil_resume_navigateur_et_systeme() {
        assert_eq!(
            libelle_appareil(Some(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
            )),
            "Chrome · Windows"
        );
        assert_eq!(
            libelle_appareil(Some(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) \
                 AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1"
            )),
            "Safari · iOS"
        );
        assert_eq!(
            libelle_appareil(Some(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0"
            )),
            "Edge · Windows"
        );
        assert_eq!(
            libelle_appareil(Some(
                "Mozilla/5.0 (Android 14; Mobile; rv:130.0) Gecko/130.0 Firefox/130.0"
            )),
            "Firefox · Android"
        );
        assert_eq!(libelle_appareil(Some("curl/8.7.1")), "Client HTTP");
        assert_eq!(libelle_appareil(Some("agent-exotique/1.0")), "Navigateur");
        assert_eq!(libelle_appareil(None), "Appareil inconnu");
        assert_eq!(libelle_appareil(Some("   ")), "Appareil inconnu");
    }

    #[test]
    fn les_applications_natives_sont_reconnues() {
        assert_eq!(
            libelle_appareil(Some(
                "SaasEtablissement/0.2.0 (Android 14; samsung SM-A135F)"
            )),
            "Application · Android"
        );
        assert_eq!(
            libelle_appareil(Some("SaasEtablissement/0.2.0 (iOS 18.1; iPhone15,2)")),
            "Application · iOS"
        );
    }
}
