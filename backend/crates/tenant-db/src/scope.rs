//! Cloisonnement des ressources non relationnelles par tenant (US-04-03,
//! architecture § 6.4) : préfixes de clés de cache Redis, de chemins de
//! stockage objet S3 et extraction du tenant porté par un payload de job.
//!
//! Ces primitives sont utilisées par la matrice de tests d'isolation croisée et
//! seront branchées sur Redis, S3 et la file de jobs par les stories qui
//! introduisent ces infrastructures (US-04-04 et suivantes).

use kernel::TenantId;

/// Préfixe de clé Redis d'un tenant : `t:{tenant_id}:{clé}`.
///
/// Refuse une clé vide, commençant par `:` ou contenant un blanc ou un
/// caractère de contrôle, afin qu'une clé forgée ne puisse pas sortir de son
/// espace de noms.
pub fn cache_key(tenant_id: TenantId, key: &str) -> Option<String> {
    if key.is_empty()
        || key.starts_with(':')
        || key.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    Some(format!("t:{tenant_id}:{key}"))
}

/// Préfixe de stockage objet d'un tenant : `tenants/{tenant_id}/{chemin}`.
///
/// Refuse les chemins vides, absolus, avec séparateur Windows, segments vides,
/// `.`, `..` ou caractères de contrôle : un chemin d'un tenant ne peut pas
/// remonter hors de son préfixe ni en désigner un autre.
pub fn storage_key(tenant_id: TenantId, relative_path: &str) -> Option<String> {
    if relative_path.is_empty()
        || relative_path.starts_with('/')
        || relative_path.contains('\\')
        || relative_path.chars().any(|c| c.is_control())
    {
        return None;
    }
    let segments: Vec<&str> = relative_path.split('/').collect();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
    {
        return None;
    }
    Some(format!("tenants/{tenant_id}/{}", segments.join("/")))
}

/// Extrait le tenant d'un payload de job ; `None` si le tenant est absent,
/// vide ou n'est pas un identifiant valide (le job doit alors être rejeté).
pub fn job_tenant(payload_tenant: Option<&str>) -> Option<TenantId> {
    let raw = payload_tenant?.trim();
    if raw.is_empty() {
        return None;
    }
    raw.parse::<TenantId>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_cles_de_cache_sont_prefixees_par_tenant() {
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();
        let cle_a = cache_key(tenant_a, "tableau-de-bord:eleves").expect("clé valide");
        let cle_b = cache_key(tenant_b, "tableau-de-bord:eleves").expect("clé valide");
        assert!(cle_a.starts_with(&format!("t:{tenant_a}:")));
        assert!(cle_b.starts_with(&format!("t:{tenant_b}:")));
        assert_ne!(cle_a, cle_b);
        assert_eq!(
            cache_key(tenant_a, "tableau-de-bord:eleves").as_deref(),
            Some(cle_a.as_str())
        );
    }

    #[test]
    fn les_cles_de_cache_invalides_sont_refusees() {
        let tenant = TenantId::new();
        for invalide in [
            "",
            ":deja-prefixee",
            "cle avec espace",
            "cle\nnouvelle-ligne",
        ] {
            assert!(
                cache_key(tenant, invalide).is_none(),
                "clé invalide acceptée : {invalide:?}"
            );
        }
    }

    #[test]
    fn les_chemins_de_stockage_sont_prefixes_par_tenant() {
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();
        let chemin_a = storage_key(tenant_a, "eleves/bulletins/2026.pdf").expect("chemin valide");
        let chemin_b = storage_key(tenant_b, "eleves/bulletins/2026.pdf").expect("chemin valide");
        assert_eq!(
            chemin_a,
            format!("tenants/{tenant_a}/eleves/bulletins/2026.pdf")
        );
        assert_eq!(
            chemin_b,
            format!("tenants/{tenant_b}/eleves/bulletins/2026.pdf")
        );
        assert!(!chemin_b.contains(&tenant_a.to_string()));
    }

    #[test]
    fn les_chemins_de_stockage_hors_prefixe_sont_refuses() {
        let tenant = TenantId::new();
        for invalide in [
            "",
            "/absolu.pdf",
            "../autre-tenant/secret.pdf",
            "eleves/../../autre-tenant/secret.pdf",
            "eleves/./fiche.pdf",
            "eleves//fiche.pdf",
            "eleves\\fiche.pdf",
            "eleves/fiche\n.pdf",
        ] {
            assert!(
                storage_key(tenant, invalide).is_none(),
                "chemin invalide accepté : {invalide:?}"
            );
        }
    }

    #[test]
    fn le_tenant_d_un_job_est_valide_ou_rejete() {
        let tenant = TenantId::new();
        assert_eq!(job_tenant(Some(&tenant.to_string())), Some(tenant));
        assert_eq!(job_tenant(Some(&format!("  {tenant}  "))), Some(tenant));
        assert_eq!(job_tenant(None), None);
        assert_eq!(job_tenant(Some("")), None);
        assert_eq!(job_tenant(Some("pas-un-uuid")), None);
    }
}
