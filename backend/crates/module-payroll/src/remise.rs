//! Devise réellement remise (FR-PAY-004, FR-PAY-008, BR-PAY-08) : un salaire fixé en
//! dollars se verse souvent en francs, et l'inverse arrive.
//!
//! Le taux est celui en vigueur le jour du versement ; il est figé avec lui, même si le
//! virement échoue et que la fiche se verse plus tard à un autre taux. Un net converti
//! en francs monte au billet de 50 francs suivant : l'employé ne reçoit jamais moins que
//! son dû, et l'écart s'écrit. Un net qui ne change pas de devise part au franc près.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::{Devise, Taux};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Etablissement, Filtres, Identifiant, Montants, devise, regle_champ, taux_json,
};
use crate::cycles::lire_cycle;
use crate::versements::lire_fiche;

/// Plus petit billet en usage : une somme plus fine ne se remet à personne.
const BILLET_CDF: i64 = 50;

/// Net d'une paie, dans la devise de son contrat.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Net {
    pub paie: Uuid,
    pub montant: i64,
    pub devise: Devise,
}

/// Nets d'un cycle, ou d'une seule de ses paies.
pub(crate) async fn lire_nets(
    op: &mut Operation<'_>,
    cycle: Uuid,
    paie: Option<Uuid>,
) -> Result<Vec<Net>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let lignes: Vec<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT id, net_minor, currency FROM payroll_items
         WHERE tenant_id = $1 AND payroll_run_id = $2 AND ($3::uuid IS NULL OR id = $3)
         ORDER BY id",
    )
    .bind(tenant_id)
    .bind(cycle)
    .bind(paie)
    .fetch_all(&mut **op)
    .await?;
    lignes
        .into_iter()
        .map(|(paie, montant, code)| {
            Ok(Net {
                paie,
                montant,
                devise: devise(&code)?,
            })
        })
        .collect()
}

struct TauxDuJour {
    id: Uuid,
    taux: Taux,
    effet: DateTime<Utc>,
}

impl TauxDuJour {
    /// Dernier taux validé à la fin de ce jour, jamais un taux à venir.
    async fn lire(op: &mut Operation<'_>, jour: NaiveDate) -> Result<Option<Self>, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let ligne: Option<(Uuid, String, String, Decimal, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, from_currency, to_currency, rate, effective_at FROM exchange_rates
             WHERE tenant_id = $1 AND status IN ('validated', 'locked') AND effective_at <= now()
               AND effective_at < ($2::date + 1)::timestamp
                                  AT TIME ZONE (SELECT timezone FROM tenant_courant())
             ORDER BY (from_currency = 'USD') DESC, effective_at DESC LIMIT 1",
        )
        .bind(tenant_id)
        .bind(jour)
        .fetch_optional(&mut **op)
        .await?;
        ligne
            .map(|(id, de, vers, valeur, effet)| {
                Ok(Self {
                    id,
                    taux: Taux {
                        de: devise(&de)?,
                        vers: devise(&vers)?,
                        valeur,
                    },
                    effet,
                })
            })
            .transpose()
    }
}

/// Somme remise, et ce que l'arrondi au billet y a ajouté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Remise {
    pub montant: i64,
    pub arrondi: i64,
}

fn convertir(net: i64, origine: Devise, taux: &Taux) -> Option<Remise> {
    let exact = taux.convertir(net, origine)?;
    let billet = match origine {
        Devise::Usd => BILLET_CDF,
        Devise::Cdf => 1,
    };
    let montant = exact.checked_add(billet - 1)? / billet * billet;
    Some(Remise {
        montant,
        arrondi: montant - exact,
    })
}

/// Devise remise à tous ceux dont le contrat est dans l'autre.
pub(crate) struct Change {
    pub vers: Devise,
    taux: TauxDuJour,
}

impl Change {
    /// `None` : personne ne change de devise, aucun taux n'est nécessaire. `lu` : taux
    /// que l'écran a montré ; un autre validé entre-temps ne s'applique pas en silence.
    pub async fn preparer(
        op: &mut Operation<'_>,
        nets: &[Net],
        vers: Option<Devise>,
        jour: NaiveDate,
        lu: Option<Uuid>,
    ) -> Result<Option<Self>, ErreurApi> {
        let Some(vers) = vers.filter(|vers| nets.iter().any(|net| net.devise != *vers)) else {
            return Ok(None);
        };
        let taux = TauxDuJour::lire(op, jour).await?.ok_or_else(|| {
            regle_champ(
                "EXCHANGE_RATE_REQUIRED",
                "currency",
                "Aucun taux de change validé n'était en vigueur ce jour-là. Faites valider un \
                 taux, puis enregistrez ce versement.",
            )
        })?;
        if lu.is_some_and(|lu| lu != taux.id) {
            return Err(ErreurApi::conflit(
                "EXCHANGE_RATE_CHANGED",
                "Un autre taux de change vient d'être validé. Relisez les montants, puis \
                 enregistrez de nouveau.",
            ));
        }
        Ok(Some(Self { vers, taux }))
    }

    pub fn taux(&self) -> Uuid {
        self.taux.id
    }

    /// `None` : ce net est déjà dans la devise remise.
    pub fn remettre(&self, net: &Net) -> Result<Option<Remise>, ErreurApi> {
        if net.devise == self.vers {
            return Ok(None);
        }
        convertir(net.montant, net.devise, &self.taux.taux)
            .map(Some)
            .ok_or_else(|| {
                regle_champ(
                    "AMOUNT_OUT_OF_RANGE",
                    "currency",
                    "Un montant converti dépasse la limite de calcul : vérifiez le taux de change.",
                )
            })
    }

    /// Un taux utilisé ne change plus (DM-INV-016).
    pub async fn verrouiller(&self, op: &mut Operation<'_>) -> Result<(), ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let _: Decimal = sqlx::query_scalar("SELECT finance_utiliser_taux($1, $2)")
            .bind(tenant_id)
            .bind(self.taux.id)
            .fetch_one(&mut **op)
            .await?;
        Ok(())
    }

    fn json(&self) -> Value {
        json!({
            "id": self.taux.id,
            "from_currency": self.taux.taux.de,
            "to_currency": self.taux.taux.vers,
            "rate": taux_json(Some(self.taux.taux.valeur)),
            "effective_at": self.taux.effet,
        })
    }
}

/// Taux `t` d'une tentative de versement, en JSON ; nul si rien n'a été converti.
#[macro_export]
#[doc(hidden)]
macro_rules! taux_applique {
    () => {
        "CASE WHEN t.id IS NOT NULL THEN jsonb_build_object(
              'id', t.id, 'from_currency', t.from_currency, 'to_currency', t.to_currency,
              'rate', trim_scale(t.rate)::text, 'effective_at', t.effective_at) END"
    };
}

/// Sommes parties, par devise du contrat, devise remise et taux : ce que la caisse ou
/// la banque a réellement sorti.
pub(crate) async fn sommes_parties(
    op: &mut Operation<'_>,
    cycle: Uuid,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(concat!(
        "SELECT jsonb_build_object(
                    'contract_currency', i.currency, 'currency', coalesce(v.currency, i.currency),
                    'employee_count', count(*), 'net_minor', sum(i.net_minor),
                    'amount_minor', sum(coalesce(v.amount_minor, i.net_minor)),
                    'rounding_minor', sum(coalesce(v.rounding_minor, 0)),
                    'exchange_rate', ",
        crate::taux_applique!(),
        ")
         FROM payslip_payments v
         JOIN payslips f ON f.tenant_id = v.tenant_id AND f.id = v.payslip_id
         JOIN payroll_items i ON i.tenant_id = f.tenant_id AND i.id = f.payroll_item_id
         LEFT JOIN exchange_rates t ON t.tenant_id = v.tenant_id AND t.id = v.exchange_rate_id
         WHERE v.tenant_id = $1 AND i.payroll_run_id = $2 AND v.status = 'paid'
         GROUP BY i.currency, coalesce(v.currency, i.currency), t.id, t.from_currency,
                  t.to_currency, t.rate, t.effective_at
         ORDER BY i.currency, coalesce(v.currency, i.currency), t.effective_at"
    ))
    .bind(tenant_id)
    .bind(cycle)
    .fetch_all(&mut **op)
    .await?)
}

#[derive(Debug, Deserialize)]
pub struct Choix {
    currency: Option<Devise>,
    payment_date: Option<NaiveDate>,
}

/// `GET /payroll/runs/{id}/payout` : ce que chaque devise de contrat donnerait dans la
/// devise choisie. L'écran montre ces sommes avant d'enregistrer, sans rien calculer.
pub async fn apercu_du_cycle(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(choix): Filtres<Choix>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    lire_cycle(&mut op, id).await?;
    let nets = lire_nets(&mut op, id, None).await?;
    let corps = apercu(&mut op, &nets, &choix).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// `GET /payroll/payslips/{id}/payout` : la même chose pour une fiche restée due.
pub async fn apercu_de_la_fiche(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(choix): Filtres<Choix>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.pay").await?;
    let fiche = lire_fiche(&mut op, id).await?;
    let nets = lire_nets(&mut op, fiche.cycle, Some(fiche.paie)).await?;
    let corps = apercu(&mut op, &nets, &choix).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn apercu(op: &mut Operation<'_>, nets: &[Net], choix: &Choix) -> Result<Value, ErreurApi> {
    let montants = Montants::de(op).await?;
    let jour = match choix.payment_date {
        Some(jour) => jour,
        None => Etablissement::lire(op).await?.jour,
    };
    let change = Change::preparer(op, nets, choix.currency, jour, None).await?;
    let mut sommes = Vec::new();
    for origine in [Devise::Usd, Devise::Cdf] {
        let (mut nombre, mut du, mut remis, mut arrondi) = (0_i64, 0_i64, 0_i64, 0_i64);
        for net in nets.iter().filter(|net| net.devise == origine) {
            let remise = match &change {
                Some(change) => change.remettre(net)?,
                None => None,
            };
            nombre += 1;
            du = du.saturating_add(net.montant);
            remis = remis.saturating_add(remise.map_or(net.montant, |remise| remise.montant));
            arrondi = arrondi.saturating_add(remise.map_or(0, |remise| remise.arrondi));
        }
        if nombre > 0 {
            sommes.push(json!({
                "contract_currency": origine,
                "currency": change.as_ref().map_or(origine, |change| change.vers),
                "employee_count": nombre,
                "net_minor": montants.json(du),
                "amount_minor": montants.json(remis),
                "rounding_minor": montants.json(arrondi),
            }));
        }
    }
    Ok(json!({
        "exchange_rate": change.as_ref().map(Change::json),
        "rounding_unit_minor": change
            .as_ref()
            .filter(|change| change.vers == Devise::Cdf)
            .map(|_| BILLET_CDF),
        "totals": sommes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taux(valeur: &str) -> Taux {
        Taux {
            de: Devise::Usd,
            vers: Devise::Cdf,
            valeur: valeur.parse().expect("taux"),
        }
    }

    #[test]
    fn un_net_converti_en_francs_monte_au_billet_suivant() {
        // 400,01 USD × 2 850 = 1 140 028,5 : 1 140 029 F, puis le billet de 50.
        assert_eq!(
            convertir(40_001, Devise::Usd, &taux("2850")),
            Some(Remise {
                montant: 1_140_050,
                arrondi: 21
            })
        );
        assert_eq!(
            convertir(40_000, Devise::Usd, &taux("2850")),
            Some(Remise {
                montant: 1_140_000,
                arrondi: 0
            }),
            "un compte rond ne bouge pas"
        );
        assert_eq!(
            convertir(0, Devise::Usd, &taux("2850")),
            Some(Remise {
                montant: 0,
                arrondi: 0
            })
        );
    }

    #[test]
    fn un_net_converti_en_dollars_reste_au_centieme() {
        assert_eq!(
            convertir(1_000_000, Devise::Cdf, &taux("2850")),
            Some(Remise {
                montant: 35_088,
                arrondi: 0
            })
        );
        assert_eq!(convertir(i64::MAX, Devise::Usd, &taux("2850")), None);
    }
}
