//! Fragments SQL partagés entre l'accueil et les écrans de détail, pour que
//! les deux affichent toujours les mêmes chiffres. Macros plutôt que
//! constantes : sqlx n'accepte que des requêtes littérales.

/// Bulletin que ce compte n'a pas encore ouvert : l'ouverture du PDF est
/// auditée par le module bulletins. Alias `rc` (`report_cards`), `$2` = compte.
macro_rules! bulletin_non_lu {
    () => {
        "NOT EXISTS (
             SELECT 1 FROM audit_events lecture
             WHERE lecture.tenant_id = rc.tenant_id AND lecture.actor_user_id = $2
               AND lecture.action = 'reportcard.downloaded' AND lecture.resource_id = rc.id)"
    };
}
pub(crate) use bulletin_non_lu;

/// Date du jour à l'heure de l'établissement, sous l'alias `j.jour`. Sans
/// `LIMIT 1`, PostgreSQL prévoit mille lignes pour la fonction : le coût estimé
/// déclenche alors une compilation JIT à chaque ouverture de l'accueil.
macro_rules! jour_local {
    () => {
        "(SELECT (now() AT TIME ZONE timezone)::date AS jour FROM tenant_courant() LIMIT 1) j"
    };
}
pub(crate) use jour_local;

/// Reste à payer échu d'une facture : ses tranches échues, ou son solde passé
/// l'échéance si elle n'est pas échelonnée. Même règle que `module-finance`.
/// Alias `f` (`invoices`) et `j.jour` (date de l'établissement).
macro_rules! montant_en_retard {
    () => {
        "(CASE WHEN f.status NOT IN ('issued', 'partially_paid') THEN 0
               ELSE coalesce(
                   (SELECT coalesce(sum(t.amount_minor - t.paid_minor)
                                    FILTER (WHERE t.due_date < j.jour), 0)
                    FROM echeances_en_vigueur t
                    WHERE t.tenant_id = f.tenant_id AND t.invoice_id = f.id
                    HAVING count(*) > 0),
                   CASE WHEN f.due_date < j.jour THEN f.balance_minor ELSE 0 END)
          END)::bigint"
    };
}
pub(crate) use montant_en_retard;
