//! Choix proposés par les filtres d'un rapport, limités à ce que l'acteur voit.

use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::{Contexte, Portee};
use crate::export::TypeRapport;

fn choix(lignes: Vec<(Uuid, String)>) -> Vec<Value> {
    lignes
        .into_iter()
        .map(|(id, nom)| json!({ "id": id, "name": nom }))
        .collect()
}

pub async fn charger(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    rapport: TypeRapport,
) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let permission = match rapport {
        TypeRapport::Effectifs => Some("enrollment.read"),
        TypeRapport::Assiduite => Some("attendance.read"),
        TypeRapport::Resultats => Some("grade.read"),
        TypeRapport::Finances => Some("invoice.read"),
        TypeRapport::Personnel | TypeRapport::Paie => None,
    };
    let mut options = json!({});
    if let Some(permission) = permission {
        let perimetre = op.perimetre(permission).await?;
        let portee = if rapport == TypeRapport::Finances {
            Portee::classes_entieres(&perimetre)
        } else {
            Portee::eleves(&perimetre)
        };
        options["classes"] = json!(choix(
            sqlx::query_as(
                "SELECT id, display_name FROM classes
                 WHERE tenant_id = $1 AND academic_year_id = $2 AND status <> 'archived'
                   AND ($3 OR id = ANY($4))
                 ORDER BY display_name",
            )
            .bind(tenant_id)
            .bind(contexte.annee_id)
            .bind(portee.tout)
            .bind(&portee.classes)
            .fetch_all(&mut **op)
            .await?,
        ));
    }
    match rapport {
        TypeRapport::Resultats => {
            options["periods"] = json!(choix(
                sqlx::query_as(
                    "SELECT id, name FROM academic_periods
                     WHERE tenant_id = $1 AND academic_year_id = $2
                     ORDER BY end_date, start_date DESC",
                )
                .bind(tenant_id)
                .bind(contexte.annee_id)
                .fetch_all(&mut **op)
                .await?,
            ));
        }
        TypeRapport::Finances => {
            options["payment_methods"] = json!(choix(
                sqlx::query_as(
                    "SELECT id, name FROM payment_methods WHERE tenant_id = $1 ORDER BY name",
                )
                .bind(tenant_id)
                .fetch_all(&mut **op)
                .await?,
            ));
        }
        TypeRapport::Paie => {
            options["runs"] = json!(choix(
                sqlx::query_as(
                    "SELECT r.id, r.period_label FROM payroll_runs r
                     WHERE r.tenant_id = $1
                       AND (r.status IN ('calculated', 'approved', 'paid', 'applied')
                            OR EXISTS (SELECT 1 FROM payroll_runs x
                                        WHERE x.tenant_id = r.tenant_id
                                          AND x.reverses_run_id = r.id AND x.status = 'applied'))
                       AND r.period_end >= $2 AND r.period_start <= $3
                     ORDER BY r.period_start DESC, r.created_at DESC",
                )
                .bind(tenant_id)
                .bind(contexte.annee_debut)
                .bind(contexte.annee_fin)
                .fetch_all(&mut **op)
                .await?,
            ));
        }
        _ => {}
    }
    Ok(options)
}
