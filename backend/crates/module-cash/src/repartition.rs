//! Répartition d'un encaissement entre des factures, sans montant perdu ni créé
//! par l'arrondi (modèle de domaine § 9).
//!
//! Le client demande un montant **dans la devise de chaque facture**. Quand elle
//! diffère de celle du paiement :
//! - le total converti demandé ne dépasse pas l'équivalent du paiement, arrondi
//!   une seule fois au plus proche ;
//! - s'il l'atteint, le paiement est entièrement consommé : 100 000 CDF à
//!   2 847,55 valent 35,12 USD, alors que 35,12 USD valent 100 006 CDF ;
//! - sinon le reste, dans la devise du paiement, devient un crédit.
//!
//! La somme des parts est obtenue par cumul arrondi, jamais par arrondis
//! indépendants : elle est donc exacte par construction.

use kernel::{Devise, Taux};
use uuid::Uuid;

/// Part demandée pour une facture, dans la devise de cette facture.
#[derive(Debug, Clone, Copy)]
pub struct Demande {
    pub facture: Uuid,
    pub devise: Devise,
    pub montant: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Affectation {
    pub facture: Uuid,
    pub devise: Devise,
    pub montant_facture: i64,
    pub montant_paiement: i64,
    /// Part de l'équivalent du paiement dans la devise de référence.
    pub montant_reference: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repartition {
    pub affectations: Vec<Affectation>,
    /// Excédent non affecté, dans la devise du paiement.
    pub credit: i64,
    /// Équivalent du paiement entier dans la devise de référence.
    pub montant_reference: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// Une conversion est nécessaire et aucun taux n'est fourni.
    TauxRequis,
    /// Le total demandé dépasse ce que le paiement permet, dans cette devise.
    Depassement {
        disponible: i64,
        devise: Devise,
    },
    /// La part vaut moins qu'une unité mineure de la devise du paiement.
    PartTropFaible {
        facture: Uuid,
    },
    Debordement,
}

/// `montant` est exprimé en unité mineure de `devise`, `reference` est la devise
/// de référence de l'établissement.
pub fn repartir(
    montant: i64,
    devise: Devise,
    reference: Devise,
    taux: Option<&Taux>,
    demandes: &[Demande],
) -> Result<Repartition, Refus> {
    let convertir = |valeur: i64, de: Devise| {
        taux.ok_or(Refus::TauxRequis)?
            .convertir(valeur, de)
            .ok_or(Refus::Debordement)
    };
    let total = |meme_devise: bool| {
        demandes
            .iter()
            .filter(|demande| (demande.devise == devise) == meme_devise)
            .try_fold(0_i64, |somme, demande| somme.checked_add(demande.montant))
            .ok_or(Refus::Debordement)
    };

    let directes = total(true)?;
    if directes > montant {
        return Err(Refus::Depassement {
            disponible: montant,
            devise,
        });
    }
    let converties = total(false)?;
    let consomme = match demandes.iter().find(|demande| demande.devise != devise) {
        None => 0,
        Some(premiere) => {
            let reste = montant - directes;
            let equivalent = convertir(reste, devise)?;
            if converties > equivalent {
                return Err(Refus::Depassement {
                    disponible: equivalent,
                    devise: premiere.devise,
                });
            }
            if converties == equivalent {
                reste
            } else {
                convertir(converties, premiere.devise)?.min(reste)
            }
        }
    };

    let montant_reference = if devise == reference {
        montant
    } else {
        convertir(montant, devise)?
    };

    let (mut cumul_converti, mut cumul_direct) = (0_i64, 0_i64);
    let mut affectations = Vec::with_capacity(demandes.len());
    for demande in demandes {
        let montant_paiement = if demande.devise == devise {
            demande.montant
        } else {
            let avant = part_cumulee(consomme, cumul_converti, converties);
            cumul_converti += demande.montant;
            part_cumulee(consomme, cumul_converti, converties) - avant
        };
        if montant_paiement <= 0 {
            return Err(Refus::PartTropFaible {
                facture: demande.facture,
            });
        }
        let part_reference = if devise == reference {
            montant_paiement
        } else if demande.devise == reference {
            demande.montant
        } else {
            let avant = convertir(cumul_direct, devise)?;
            cumul_direct += demande.montant;
            convertir(cumul_direct, devise)? - avant
        };
        affectations.push(Affectation {
            facture: demande.facture,
            devise: demande.devise,
            montant_facture: demande.montant,
            montant_paiement,
            montant_reference: part_reference,
        });
    }

    let credit = montant - directes - consomme;
    ajuster_reference(&mut affectations, montant_reference, credit);
    Ok(Repartition {
        affectations,
        credit,
        montant_reference,
    })
}

/// Part arrondie de `total` après `cumul` sur `somme`.
fn part_cumulee(total: i64, cumul: i64, somme: i64) -> i64 {
    if somme == 0 {
        return 0;
    }
    let (total, cumul, somme) = (i128::from(total), i128::from(cumul), i128::from(somme));
    // Le quotient est borné par `total`, qui tient dans un i64.
    i64::try_from((2 * total * cumul + somme) / (2 * somme)).unwrap_or(i64::MAX)
}

/// Sans crédit, les équivalents des affectations totalisent exactement celui du
/// paiement ; avec un crédit, ils ne le dépassent jamais. L'écart d'arrondi est
/// porté par la plus grosse affectation.
fn ajuster_reference(affectations: &mut [Affectation], cible: i64, credit: i64) {
    let somme: i64 = affectations.iter().map(|a| a.montant_reference).sum();
    let ecart = cible - somme;
    if ecart == 0 || (credit > 0 && ecart > 0) {
        return;
    }
    if let Some(principale) = affectations.iter_mut().max_by_key(|a| a.montant_reference) {
        principale.montant_reference = (principale.montant_reference + ecart).max(0);
    }
}

/// Affectation active d'un paiement, telle qu'enregistrée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Active {
    pub id: Uuid,
    pub facture: Uuid,
    pub montant_facture: i64,
    pub montant_paiement: i64,
}

/// Effet d'un remboursement sur une affectation : elle est annulée, puis
/// remplacée si une part reste acquise à la facture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Liberation {
    pub id: Uuid,
    pub facture: Uuid,
    /// `(montant paiement, montant facture)` conservés.
    pub conserve: Option<(i64, i64)>,
}

/// Libère `a_rendre` (devise du paiement) en commençant par les premières
/// affectations de la liste. Une part conservée garde la proportion d'origine,
/// donc le taux d'origine, et vaut au moins une unité mineure de la facture.
pub fn liberer(actives: &[Active], a_rendre: i64) -> Vec<Liberation> {
    let mut reste = a_rendre;
    let mut liberations = Vec::new();
    for active in actives {
        if reste <= 0 {
            break;
        }
        let rendu = reste.min(active.montant_paiement);
        reste -= rendu;
        let garde = active.montant_paiement - rendu;
        liberations.push(Liberation {
            id: active.id,
            facture: active.facture,
            conserve: (garde > 0).then(|| {
                let part = part_cumulee(active.montant_facture, garde, active.montant_paiement);
                (garde, part.max(1))
            }),
        });
    }
    liberations
}

/// Équivalent d'une partie d'un montant dont l'équivalent total est figé, au
/// taux d'origine : la dernière partie reçoit le reste exact.
pub fn equivalent_partiel(partie: i64, deja: i64, total: i64, equivalent_total: i64) -> i64 {
    part_cumulee(equivalent_total, deja + partie, total)
        - part_cumulee(equivalent_total, deja, total)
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

    fn demande(devise: Devise, montant: i64) -> Demande {
        Demande {
            facture: Uuid::now_v7(),
            devise,
            montant,
        }
    }

    fn verifier(montant: i64, repartition: &Repartition) {
        let paye: i64 = repartition
            .affectations
            .iter()
            .map(|a| a.montant_paiement)
            .sum();
        let reference: i64 = repartition
            .affectations
            .iter()
            .map(|a| a.montant_reference)
            .sum();
        assert_eq!(paye + repartition.credit, montant, "aucun montant perdu");
        assert!(repartition.credit >= 0);
        if repartition.credit == 0 {
            assert_eq!(reference, repartition.montant_reference);
        } else {
            assert!(reference <= repartition.montant_reference);
        }
        assert!(
            repartition
                .affectations
                .iter()
                .all(|a| a.montant_paiement > 0 && a.montant_reference >= 0)
        );
    }

    #[test]
    fn un_paiement_cdf_solde_une_facture_usd_au_taux_valide() {
        // Exemple du modèle § 9.2 : 250 000 CDF à 2 500 soldent 100 USD.
        let r = repartir(
            250_000,
            Devise::Cdf,
            Devise::Usd,
            Some(&taux("2500")),
            &[demande(Devise::Usd, 10_000)],
        )
        .expect("répartition");
        assert_eq!(r.affectations[0].montant_paiement, 250_000);
        assert_eq!(r.affectations[0].montant_reference, 10_000);
        assert_eq!((r.credit, r.montant_reference), (0, 10_000));
    }

    #[test]
    fn l_arrondi_ne_refuse_pas_un_paiement_entierement_affecte() {
        // 100 000 CDF valent 35,12 USD, mais 35,12 USD valent 100 006 CDF.
        let r = repartir(
            100_000,
            Devise::Cdf,
            Devise::Usd,
            Some(&taux("2847.55")),
            &[demande(Devise::Usd, 1_756), demande(Devise::Usd, 1_756)],
        )
        .expect("répartition");
        verifier(100_000, &r);
        assert_eq!(r.credit, 0);
        assert_eq!(r.montant_reference, 3_512);
        assert!(r.affectations.iter().all(|a| a.montant_reference == 1_756));
    }

    #[test]
    fn un_centime_de_trop_est_refuse_avec_le_montant_disponible() {
        let refus = repartir(
            100_000,
            Devise::Cdf,
            Devise::Usd,
            Some(&taux("2847.55")),
            &[demande(Devise::Usd, 3_513)],
        );
        assert_eq!(
            refus,
            Err(Refus::Depassement {
                disponible: 3_512,
                devise: Devise::Usd
            })
        );
        let refus = repartir(
            5_000,
            Devise::Usd,
            Devise::Usd,
            None,
            &[demande(Devise::Usd, 3_000), demande(Devise::Usd, 2_001)],
        );
        assert_eq!(
            refus,
            Err(Refus::Depassement {
                disponible: 5_000,
                devise: Devise::Usd
            })
        );
    }

    #[test]
    fn l_excedent_devient_un_credit_dans_la_devise_du_paiement() {
        let r = repartir(
            300_000,
            Devise::Cdf,
            Devise::Usd,
            Some(&taux("2500")),
            &[demande(Devise::Usd, 10_000)],
        )
        .expect("répartition");
        verifier(300_000, &r);
        assert_eq!(r.credit, 50_000);
        assert_eq!(r.montant_reference, 12_000);
        let sans_facture = repartir(4_000, Devise::Usd, Devise::Usd, None, &[]).expect("avance");
        assert_eq!(sans_facture.credit, 4_000);
    }

    #[test]
    fn des_factures_des_deux_devises_se_reglent_avec_un_seul_paiement() {
        let r = repartir(
            200_000,
            Devise::Cdf,
            Devise::Usd,
            Some(&taux("2847.55")),
            &[
                demande(Devise::Cdf, 60_001),
                demande(Devise::Usd, 2_500),
                demande(Devise::Usd, 2_416),
            ],
        )
        .expect("répartition");
        verifier(200_000, &r);
        assert_eq!(r.affectations[0].montant_paiement, 60_001);
        assert_eq!(r.credit, 0);
    }

    #[test]
    fn une_conversion_sans_taux_est_refusee_et_le_reste_non() {
        assert_eq!(
            repartir(
                1_000,
                Devise::Cdf,
                Devise::Usd,
                None,
                &[demande(Devise::Cdf, 1_000)]
            ),
            Err(Refus::TauxRequis),
            "l'équivalent de référence exige un taux"
        );
        assert!(
            repartir(
                1_000,
                Devise::Cdf,
                Devise::Cdf,
                None,
                &[demande(Devise::Cdf, 1_000)]
            )
            .is_ok()
        );
    }

    #[test]
    fn une_part_inferieure_a_un_centime_est_refusee() {
        let facture = demande(Devise::Cdf, 10);
        assert_eq!(
            repartir(
                100,
                Devise::Usd,
                Devise::Usd,
                Some(&taux("2847.55")),
                &[facture, demande(Devise::Cdf, 2_838)]
            ),
            Err(Refus::PartTropFaible {
                facture: facture.facture
            })
        );
    }

    #[test]
    fn les_invariants_tiennent_sur_des_milliers_de_cas() {
        // Générateur congruentiel : cas reproductibles, sans dépendance.
        let mut graine = 20_261_224_u64;
        let mut tirer = |max: u64| {
            graine = graine
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (graine >> 33) % max
        };
        let mut acceptes = 0;
        for _ in 0..20_000 {
            let (devise, reference) = match tirer(4) {
                0 => (Devise::Cdf, Devise::Usd),
                1 => (Devise::Usd, Devise::Usd),
                2 => (Devise::Usd, Devise::Cdf),
                _ => (Devise::Cdf, Devise::Cdf),
            };
            let valeur = format!("{}.{:04}", 900 + tirer(3_000), tirer(10_000));
            let t = taux(&valeur);
            let montant = 1 + i64::try_from(tirer(5_000_000)).expect("borne");
            let demandes: Vec<Demande> = (0..tirer(5))
                .map(|_| {
                    let autre = tirer(2) == 0;
                    let devise_facture = if autre { Devise::Usd } else { Devise::Cdf };
                    let base = if devise_facture == devise {
                        montant
                    } else {
                        t.convertir(montant, devise).expect("conversion")
                    };
                    demande(
                        devise_facture,
                        1 + base * i64::try_from(tirer(40)).expect("borne") / 100,
                    )
                })
                .collect();
            if let Ok(repartition) = repartir(montant, devise, reference, Some(&t), &demandes) {
                verifier(montant, &repartition);
                acceptes += 1;
            }
        }
        assert!(acceptes > 5_000, "trop peu de cas acceptés : {acceptes}");
    }

    #[test]
    fn un_paiement_egal_a_l_equivalent_ne_laisse_jamais_de_credit() {
        for montant in (1..3_000_000).step_by(7_919) {
            let t = taux("2847.55");
            let equivalent = t.convertir(montant, Devise::Cdf).expect("conversion");
            if equivalent == 0 {
                continue;
            }
            let r = repartir(
                montant,
                Devise::Cdf,
                Devise::Usd,
                Some(&t),
                &[demande(Devise::Usd, equivalent)],
            )
            .expect("répartition");
            verifier(montant, &r);
            assert_eq!(r.credit, 0, "montant {montant}");
            assert_eq!(r.affectations[0].montant_reference, equivalent);
        }
    }

    #[test]
    fn un_remboursement_libere_les_dernieres_affectations_au_taux_d_origine() {
        let active = |paye, facture| Active {
            id: Uuid::now_v7(),
            facture: Uuid::now_v7(),
            montant_facture: facture,
            montant_paiement: paye,
        };
        let actives = [active(100_000, 4_000), active(150_000, 6_000)];
        let liberations = liberer(&actives, 125_000);
        assert_eq!(liberations.len(), 2);
        assert_eq!(liberations[0].conserve, None);
        assert_eq!(liberations[1].conserve, Some((125_000, 5_000)));
        assert!(liberer(&actives, 0).is_empty());
        assert_eq!(liberer(&actives, 250_000)[1].conserve, None);
        // Reste infime : l'affectation garde au moins un centime.
        assert_eq!(liberer(&actives, 99_999)[0].conserve, Some((1, 1)));
    }

    #[test]
    fn les_equivalents_de_remboursements_partiels_totalisent_l_equivalent_d_origine() {
        let (total, equivalent) = (100_000, 3_512);
        let mut deja = 0;
        let mut somme = 0;
        for partie in [33_333, 33_333, 33_334] {
            somme += equivalent_partiel(partie, deja, total, equivalent);
            deja += partie;
        }
        assert_eq!(somme, equivalent);
    }
}
