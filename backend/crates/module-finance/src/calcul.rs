//! Calculs de facturation, sans accès à la base : répartition d'un montant,
//! remises et échéancier. Tout est entier, en unité mineure.
//!
//! Invariant : la somme des parts égale toujours le montant réparti, donc la
//! somme des lignes et celle des échéances égalent le total de la facture.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use kernel::Devise;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use uuid::Uuid;

/// Répartit `montant` au prorata des `poids`, au plus fort reste (à égalité,
/// la première part reçoit l'unité). Si `montant` ne dépasse pas la somme des
/// poids, aucune part ne dépasse son poids.
pub fn repartir(montant: i64, poids: &[i64]) -> Vec<i64> {
    let somme: i128 = poids.iter().map(|p| i128::from(*p)).sum();
    if somme <= 0 || montant <= 0 {
        return vec![0; poids.len()];
    }
    let montant = i128::from(montant);
    let mut parts: Vec<i128> = Vec::with_capacity(poids.len());
    let mut restes: Vec<(i128, usize)> = Vec::with_capacity(poids.len());
    for (rang, poids) in poids.iter().enumerate() {
        let produit = montant * i128::from(*poids);
        parts.push(produit / somme);
        restes.push((produit % somme, rang));
    }
    let manquant = montant - parts.iter().sum::<i128>();
    restes.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, rang) in restes
        .iter()
        .take(usize::try_from(manquant).unwrap_or_default())
    {
        parts[*rang] += 1;
    }
    // Chaque part est comprise entre 0 et `montant`, qui tient dans un i64.
    parts
        .into_iter()
        .map(|part| i64::try_from(part).unwrap_or_default())
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum ValeurRemise {
    /// Pourcentage du montant brut des lignes concernées.
    Pourcentage(Decimal),
    /// Montant fixe pour l'année ; `reste` n'a pas encore été déduit.
    Fixe { devise: Devise, reste: i64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Remise {
    pub id: Uuid,
    /// Frais visé ; `None` : tous les frais de l'année.
    pub frais: Option<Uuid>,
    pub valeur: ValeurRemise,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ligne {
    pub frais: Uuid,
    /// Version du frais facturée.
    pub version: i64,
    pub libelle: String,
    pub brut: i64,
    /// Part de chaque remise déduite de cette ligne.
    pub remises: Vec<(Uuid, i64)>,
    /// Connue une fois l'échéancier de la facture établi.
    pub echeance: Option<NaiveDate>,
}

impl Ligne {
    pub fn nouvelle(frais: Uuid, version: i64, libelle: impl Into<String>, brut: i64) -> Self {
        Self {
            frais,
            version,
            libelle: libelle.into(),
            brut,
            remises: Vec::new(),
            echeance: None,
        }
    }

    pub fn remise(&self) -> i64 {
        self.remises.iter().map(|(_, montant)| montant).sum()
    }

    pub fn net(&self) -> i64 {
        self.brut - self.remise()
    }

    fn deduire(&mut self, remise: Uuid, montant: i64) {
        let montant = montant.min(self.net());
        if montant > 0 {
            self.remises.push((remise, montant));
        }
    }
}

/// Déduit les remises des lignes d'une facture. Les pourcentages portent sur le
/// montant brut et s'additionnent ; les montants fixes s'imputent ensuite sur
/// le reste, jusqu'à épuisement. Une ligne ne devient jamais négative, et une
/// remise fixe d'une autre devise ne s'applique pas (aucun taux implicite).
pub fn appliquer_remises(devise: Devise, lignes: &mut [Ligne], remises: &[Remise]) {
    let concernees = |lignes: &[Ligne], remise: &Remise| -> Vec<usize> {
        (0..lignes.len())
            .filter(|rang| {
                remise
                    .frais
                    .is_none_or(|frais| lignes[*rang].frais == frais)
            })
            .collect()
    };
    for remise in remises {
        let ValeurRemise::Pourcentage(taux) = &remise.valeur else {
            continue;
        };
        let rangs = concernees(lignes, remise);
        let bruts: Vec<i64> = rangs.iter().map(|rang| lignes[*rang].brut).collect();
        let montant = pourcentage(bruts.iter().sum(), *taux);
        for (rang, part) in rangs.iter().zip(repartir(montant, &bruts)) {
            lignes[*rang].deduire(remise.id, part);
        }
    }
    for remise in remises {
        let ValeurRemise::Fixe {
            devise: monnaie,
            reste,
        } = &remise.valeur
        else {
            continue;
        };
        if *monnaie != devise {
            continue;
        }
        let rangs = concernees(lignes, remise);
        let nets: Vec<i64> = rangs.iter().map(|rang| lignes[*rang].net()).collect();
        let montant = (*reste).min(nets.iter().sum());
        for (rang, part) in rangs.iter().zip(repartir(montant, &nets)) {
            lignes[*rang].deduire(remise.id, part);
        }
    }
}

/// `montant × taux %`, arrondi une seule fois à l'unité mineure.
fn pourcentage(montant: i64, taux: Decimal) -> i64 {
    (Decimal::from(montant) * taux / Decimal::ONE_HUNDRED)
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .unwrap_or_default()
        .clamp(0, montant.max(0))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Echeance {
    pub libelle: String,
    pub date: NaiveDate,
    pub montant: i64,
}

/// Échéancier d'une facture : chaque ligne suit l'échéancier de son frais au
/// prorata de son net, et les échéances de même date sont regroupées. Une
/// échéance ne précède jamais l'émission.
pub fn echeancier(lignes: &[(i64, &[Echeance])], emission: NaiveDate) -> Vec<Echeance> {
    let mut par_date: BTreeMap<NaiveDate, (Vec<&str>, i64)> = BTreeMap::new();
    for (net, modele) in lignes {
        if modele.is_empty() {
            if *net > 0 {
                let groupe = par_date.entry(emission).or_default();
                groupe.1 += net;
            }
            continue;
        }
        let poids: Vec<i64> = modele.iter().map(|echeance| echeance.montant).collect();
        for (echeance, part) in modele.iter().zip(repartir(*net, &poids)) {
            if part == 0 {
                continue;
            }
            let groupe = par_date.entry(echeance.date.max(emission)).or_default();
            if !groupe.0.contains(&echeance.libelle.as_str()) {
                groupe.0.push(&echeance.libelle);
            }
            groupe.1 += part;
        }
    }
    par_date
        .into_iter()
        .map(|(date, (libelles, montant))| Echeance {
            libelle: if libelles.is_empty() {
                "Paiement unique".to_string()
            } else {
                libelles.join(" + ")
            },
            date,
            montant,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(texte: &str) -> NaiveDate {
        texte.parse().expect("date")
    }

    fn dec(texte: &str) -> Decimal {
        texte.parse().expect("décimal")
    }

    fn echeance(libelle: &str, date: &str, montant: i64) -> Echeance {
        Echeance {
            libelle: libelle.into(),
            date: jour(date),
            montant,
        }
    }

    /// Générateur déterministe : les cas sont variés mais reproductibles.
    fn tirage(graine: &mut u64, borne: i64) -> i64 {
        *graine = graine
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((*graine >> 33) % u64::try_from(borne).expect("borne")).expect("i64")
    }

    #[test]
    fn la_repartition_ne_perd_ni_ne_cree_aucun_centime() {
        assert_eq!(repartir(10_000, &[1, 1, 1]), vec![3_334, 3_333, 3_333]);
        assert_eq!(repartir(100, &[3_333, 3_333, 3_334]), vec![33, 33, 34]);
        assert_eq!(repartir(1, &[7, 7, 7]), vec![1, 0, 0]);
        assert_eq!(repartir(2, &[1, 1, 1]), vec![1, 1, 0]);
        assert_eq!(repartir(0, &[5, 5]), vec![0, 0]);
        assert_eq!(repartir(5, &[0, 0]), vec![0, 0]);
        assert_eq!(
            repartir(i64::MAX, &[i64::MAX, i64::MAX])
                .iter()
                .sum::<i64>(),
            i64::MAX
        );
    }

    #[test]
    fn la_repartition_reste_exacte_sur_des_valeurs_quelconques() {
        let mut graine = 20_261_224;
        for _ in 0..20_000 {
            let nombre = 1 + tirage(&mut graine, 9);
            let poids: Vec<i64> = (0..nombre)
                .map(|_| tirage(&mut graine, 1_000_003))
                .collect();
            let somme: i64 = poids.iter().sum();
            if somme == 0 {
                continue;
            }
            let montant = tirage(&mut graine, somme + 1);
            let parts = repartir(montant, &poids);
            assert_eq!(
                parts.iter().sum::<i64>(),
                montant,
                "{montant} sur {poids:?}"
            );
            assert!(
                parts
                    .iter()
                    .zip(&poids)
                    .all(|(part, poids)| 0 <= *part && part <= poids)
            );
        }
    }

    #[test]
    fn un_pourcentage_est_arrondi_une_seule_fois_pour_toute_la_facture() {
        // 33,33 + 33,33 + 33,34 à 12,5 % : 12,50 au total, pas 3 × 4,17 = 12,51.
        let frais = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let mut lignes: Vec<Ligne> = frais
            .iter()
            .zip([3_333, 3_333, 3_334])
            .map(|(id, brut)| Ligne::nouvelle(*id, 1, "Frais", brut))
            .collect();
        let remise = Remise {
            id: Uuid::now_v7(),
            frais: None,
            valeur: ValeurRemise::Pourcentage(dec("12.5")),
        };
        appliquer_remises(Devise::Usd, &mut lignes, std::slice::from_ref(&remise));
        assert_eq!(lignes.iter().map(Ligne::remise).sum::<i64>(), 1_250);
        assert_eq!(lignes.iter().map(Ligne::net).sum::<i64>(), 8_750);
    }

    #[test]
    fn une_exoneration_totale_donne_un_net_nul_sans_jamais_etre_negative() {
        let frais = Uuid::now_v7();
        let mut lignes = vec![Ligne::nouvelle(frais, 1, "Minerval", 10_001)];
        let remises = [
            Remise {
                id: Uuid::now_v7(),
                frais: Some(frais),
                valeur: ValeurRemise::Pourcentage(dec("60")),
            },
            Remise {
                id: Uuid::now_v7(),
                frais: None,
                valeur: ValeurRemise::Pourcentage(dec("60")),
            },
            Remise {
                id: Uuid::now_v7(),
                frais: None,
                valeur: ValeurRemise::Fixe {
                    devise: Devise::Usd,
                    reste: 500,
                },
            },
        ];
        appliquer_remises(Devise::Usd, &mut lignes, &remises);
        assert_eq!((lignes[0].remise(), lignes[0].net()), (10_001, 0));
    }

    #[test]
    fn une_remise_fixe_vise_son_frais_et_sa_devise() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let nouvelles = || {
            vec![
                Ligne::nouvelle(a, 1, "A", 5_000),
                Ligne::nouvelle(b, 1, "B", 7_000),
            ]
        };
        let remise = |frais, devise| Remise {
            id: Uuid::now_v7(),
            frais,
            valeur: ValeurRemise::Fixe {
                devise,
                reste: 6_001,
            },
        };
        let mut lignes = nouvelles();
        appliquer_remises(Devise::Usd, &mut lignes, &[remise(Some(a), Devise::Usd)]);
        assert_eq!((lignes[0].net(), lignes[1].net()), (0, 7_000));
        let mut lignes = nouvelles();
        appliquer_remises(Devise::Usd, &mut lignes, &[remise(None, Devise::Usd)]);
        assert_eq!(lignes.iter().map(Ligne::net).sum::<i64>(), 5_999);
        let mut lignes = nouvelles();
        appliquer_remises(Devise::Usd, &mut lignes, &[remise(None, Devise::Cdf)]);
        assert_eq!(lignes.iter().map(Ligne::net).sum::<i64>(), 12_000);
    }

    #[test]
    fn lignes_et_echeances_egalent_le_total_quelles_que_soient_les_remises() {
        let mut graine = 7;
        for _ in 0..3_000 {
            let modeles: Vec<(Uuid, i64, Vec<Echeance>)> = (0..1 + tirage(&mut graine, 4))
                .map(|_| {
                    let tranches: Vec<Echeance> = (0..1 + tirage(&mut graine, 4))
                        .map(|rang| Echeance {
                            libelle: format!("Tranche {}", rang + 1),
                            date: jour("2026-10-15")
                                + chrono::Days::new(30 * u64::try_from(rang).expect("rang")),
                            montant: 1 + tirage(&mut graine, 99_991),
                        })
                        .collect();
                    (
                        Uuid::now_v7(),
                        tranches.iter().map(|t| t.montant).sum(),
                        tranches,
                    )
                })
                .collect();
            let mut lignes: Vec<Ligne> = modeles
                .iter()
                .map(|(id, montant, _)| Ligne::nouvelle(*id, 1, "Frais", *montant))
                .collect();
            let remises = [
                Remise {
                    id: Uuid::now_v7(),
                    frais: None,
                    valeur: ValeurRemise::Pourcentage(Decimal::new(
                        1 + tirage(&mut graine, 10_000),
                        2,
                    )),
                },
                Remise {
                    id: Uuid::now_v7(),
                    frais: Some(modeles[0].0),
                    valeur: ValeurRemise::Fixe {
                        devise: Devise::Usd,
                        reste: 1 + tirage(&mut graine, 50_000),
                    },
                },
            ];
            appliquer_remises(Devise::Usd, &mut lignes, &remises);
            let brut: i64 = lignes.iter().map(|ligne| ligne.brut).sum();
            let total: i64 = lignes.iter().map(Ligne::net).sum();
            assert_eq!(total, brut - lignes.iter().map(Ligne::remise).sum::<i64>());
            assert!(lignes.iter().all(|ligne| ligne.net() >= 0));
            let entrees: Vec<(i64, &[Echeance])> = lignes
                .iter()
                .zip(&modeles)
                .map(|(ligne, (_, _, tranches))| (ligne.net(), tranches.as_slice()))
                .collect();
            let echeances = echeancier(&entrees, jour("2026-11-01"));
            assert_eq!(echeances.iter().map(|e| e.montant).sum::<i64>(), total);
            assert!(
                echeances
                    .iter()
                    .all(|e| e.montant > 0 && e.date >= jour("2026-11-01"))
            );
        }
    }

    #[test]
    fn les_echeances_de_meme_date_sont_regroupees() {
        let minerval = [
            echeance("1re tranche", "2026-09-15", 6_000),
            echeance("2e tranche", "2027-01-15", 4_000),
        ];
        let inscription = [echeance("Inscription", "2026-09-15", 2_500)];
        let echeances = echeancier(
            &[(10_000, &minerval), (2_500, &inscription)],
            jour("2026-09-01"),
        );
        assert_eq!(
            echeances,
            vec![
                echeance("1re tranche + Inscription", "2026-09-15", 8_500),
                echeance("2e tranche", "2027-01-15", 4_000),
            ]
        );
        // Émise après la première échéance : celle-ci devient exigible à l'émission.
        assert_eq!(
            echeancier(&[(10_000, &minerval)], jour("2026-12-24"))[0].date,
            jour("2026-12-24")
        );
    }
}
