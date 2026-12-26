//! Tests du moteur de paie, sans base de données. Les pourcentages employés
//! sont des nombres d'essai, pas des taux légaux.

use chrono::NaiveDate;
use kernel::Devise;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::calcul::*;

fn jour(texte: &str) -> NaiveDate {
    texte.parse().expect("date")
}

fn decembre() -> Periode {
    Periode::mois(jour("2026-12-01"), jour("2026-12-31")).expect("mois civil")
}

fn contrat(debut: &str, fin: Option<&str>, salaire: i64) -> Contrat {
    Contrat {
        id: Uuid::now_v7(),
        debut: jour(debut),
        fin: fin.map(jour),
        etat: EtatContrat::EnVigueur,
        devise: Devise::Usd,
        salaire_mensuel: salaire,
        revisions: Vec::new(),
        rubriques: Vec::new(),
    }
}

fn permanent(salaire: i64) -> Contrat {
    contrat("2024-09-01", None, salaire)
}

fn revision(effet: &str, salaire: i64) -> Revision {
    Revision {
        effet: jour(effet),
        salaire_mensuel: salaire,
        devise: Devise::Usd,
    }
}

fn rubrique(libelle: &str, nature: Nature, valeur: Valeur) -> Rubrique {
    Rubrique {
        id: Uuid::now_v7(),
        libelle: libelle.into(),
        nature,
        valeur: Some(valeur),
        ordre: 1,
        effet_du: jour("2024-09-01"),
        effet_au: None,
        motif: None,
    }
}

fn sur_base(taux: &str) -> Valeur {
    Valeur::Pourcentage {
        taux: taux.parse().expect("taux"),
        assiette: Assiette::SalaireBase,
    }
}

fn sur_brut(taux: &str) -> Valeur {
    Valeur::Pourcentage {
        taux: taux.parse().expect("taux"),
        assiette: Assiette::Brut,
    }
}

fn par_unite(prix: i64, quantite: &str) -> Valeur {
    Valeur::ParUnite {
        prix,
        devise: Devise::Usd,
        quantite: quantite.parse().expect("quantité"),
    }
}

fn avance(demandee_le: &str, reste: i64) -> Avance {
    Avance {
        id: Uuid::now_v7(),
        motif: "Soins".into(),
        devise: Devise::Usd,
        reste,
        par_cycle: None,
        demandee_le: jour(demandee_le),
    }
}

fn employe(contrats: Vec<Contrat>) -> Employe {
    Employe {
        contrats,
        ..Employe::default()
    }
}

fn payer(contrats: Vec<Contrat>) -> Bulletin {
    calculer(decembre(), &employe(contrats), false).expect("bulletin")
}

fn anomalies(contrats: Vec<Contrat>) -> Vec<Anomalie> {
    calculer(decembre(), &employe(contrats), false).expect_err("anomalie attendue")
}

/// Les totaux sont la somme des lignes et le net n'est jamais négatif.
fn verifier_coherence(bulletin: &Bulletin) {
    let somme = |nature: NatureLigne| -> i64 {
        bulletin
            .lignes
            .iter()
            .filter(|ligne| ligne.nature == nature)
            .map(|ligne| ligne.montant)
            .sum()
    };
    assert_eq!(somme(NatureLigne::Base), bulletin.base);
    assert_eq!(
        bulletin.brut,
        bulletin.base - somme(NatureLigne::Absence) + somme(NatureLigne::Gain)
    );
    assert_eq!(bulletin.retenues, somme(NatureLigne::Retenue));
    assert_eq!(bulletin.avances, somme(NatureLigne::Avance));
    assert_eq!(bulletin.patronal, somme(NatureLigne::Patronale));
    assert_eq!(
        bulletin.net,
        bulletin.brut - bulletin.retenues - bulletin.avances - bulletin.deja_regle
            + bulletin.trop_percu
    );
    assert!(bulletin.net >= 0);
    assert!(bulletin.trop_percu == 0 || bulletin.net == 0);
}

#[test]
fn seul_un_mois_civil_entier_forme_une_periode() {
    for (debut, fin, attendu) in [
        ("2026-12-01", "2026-12-31", Some(31)),
        ("2027-02-01", "2027-02-28", Some(28)),
        ("2028-02-01", "2028-02-29", Some(29)),
        ("2026-12-01", "2026-12-30", None),
        ("2026-12-02", "2027-01-01", None),
        ("2026-11-01", "2026-12-31", None),
        ("2026-12-31", "2026-12-01", None),
    ] {
        let periode = Periode::mois(jour(debut), jour(fin));
        assert_eq!(periode.map(|p| p.jours()), attendu, "{debut} → {fin}");
    }
}

#[test]
fn un_mois_complet_donne_exactement_le_salaire_du_contrat() {
    for salaire in [0, 1, 33_333, 40_001, 99_999_999] {
        let bulletin = payer(vec![permanent(salaire)]);
        assert_eq!((bulletin.base, bulletin.net), (salaire, salaire));
        assert_eq!(bulletin.lignes[0].note, None);
        verifier_coherence(&bulletin);
    }
}

#[test]
fn une_embauche_en_cours_de_mois_est_proratisee_et_justifiee() {
    let bulletin = payer(vec![contrat("2026-12-10", None, 40_000)]);
    // 400,00 × 22 / 31 = 283,870… → 283,87.
    assert_eq!(bulletin.base, 28_387);
    assert_eq!((bulletin.jours_couverts, bulletin.jours_periode), (22, 31));
    assert_eq!(
        bulletin.lignes[0].note.as_deref(),
        Some("22 jours sur 31, salaire mensuel 400,00\u{a0}USD")
    );
    assert_eq!(
        bulletin.remarques,
        [Remarque::Prorata { jours: 22, sur: 31 }]
    );
}

#[test]
fn un_depart_en_cours_de_mois_est_paye_jusqu_au_dernier_jour_inclus() {
    let mut termine = contrat("2024-09-01", Some("2026-12-15"), 40_000);
    termine.etat = EtatContrat::Termine;
    // 400,00 × 15 / 31 = 193,548… → 193,55.
    assert_eq!(payer(vec![termine]).base, 19_355);
}

#[test]
fn la_revision_salariale_vaut_a_partir_de_sa_date_d_effet() {
    let mut revise = permanent(40_000);
    revise.revisions = vec![revision("2026-11-15", 45_000)];
    assert_eq!(payer(vec![revise.clone()]).base, 45_000);

    revise.revisions = vec![revision("2027-01-01", 90_000)];
    assert_eq!(payer(vec![revise.clone()]).base, 40_000, "révision future");

    // 14 jours à 400,00 et 17 à 450,00 : (5 600 + 7 650) / 31 = 427,419… → 427,42.
    revise.revisions = vec![revision("2026-12-15", 45_000)];
    let bulletin = payer(vec![revise.clone()]);
    assert_eq!(bulletin.base, 42_742);
    assert_eq!(
        bulletin.lignes[0].note.as_deref(),
        Some("14 jours à 400,00\u{a0}USD puis 17 jours à 450,00\u{a0}USD, sur 31 jours")
    );
    assert!(
        bulletin.remarques.is_empty(),
        "le mois est couvert en entier"
    );

    revise.revisions = vec![
        revision("2026-11-01", 50_000),
        revision("2026-11-01", 60_000),
    ];
    assert_eq!(
        payer(vec![revise]).base,
        60_000,
        "à date égale, la dernière saisie"
    );
}

#[test]
fn deux_contrats_successifs_paient_chaque_jour_une_seule_fois() {
    for fin in 1..31 {
        let fin = jour("2026-12-01") + chrono::Days::new(fin - 1);
        let mut premier = permanent(40_000);
        premier.fin = Some(fin);
        premier.etat = EtatContrat::Termine;
        let mut second = permanent(40_000);
        second.debut = fin.succ_opt().expect("lendemain");
        let bulletin = payer(vec![second.clone(), premier]);
        assert_eq!(bulletin.base, 40_000, "coupure au {fin}");
        assert_eq!(
            bulletin.contrat,
            Some(second.id),
            "le dernier contrat identifie la ligne"
        );
    }
}

#[test]
fn une_interruption_entre_deux_contrats_n_est_pas_payee() {
    let bulletin = payer(vec![
        contrat("2024-09-01", Some("2026-12-10"), 31_000),
        contrat("2026-12-21", None, 62_000),
    ]);
    // 10 jours à 310,00 et 11 jours à 620,00, sur 31.
    assert_eq!(bulletin.base, 10_000 + 22_000);
    assert_eq!(bulletin.jours_couverts, 21);
}

#[test]
fn les_gains_forment_le_brut_et_les_retenues_suivent_leur_assiette() {
    let mut paye = permanent(40_000);
    paye.rubriques = vec![
        rubrique("Contribution d'essai", Nature::Patronale, sur_brut("9")),
        rubrique("Retenue sur base", Nature::Retenue, sur_base("5")),
        rubrique("Retenue sur brut", Nature::Retenue, sur_brut("3")),
        rubrique("Retenue fixe", Nature::Retenue, Valeur::Fixe(500)),
        rubrique("Transport", Nature::Gain, Valeur::Fixe(3_000)),
        rubrique("Prime d'essai", Nature::Gain, sur_base("10")),
    ];
    let bulletin = payer(vec![paye]);
    assert_eq!(bulletin.brut, 40_000 + 3_000 + 4_000);
    assert_eq!(bulletin.retenues, 2_000 + 1_410 + 500);
    assert_eq!(bulletin.patronal, 4_230, "informative : absente du net");
    assert_eq!(bulletin.net, 47_000 - 3_910);
    let brut = bulletin
        .lignes
        .iter()
        .find(|ligne| ligne.libelle == "Retenue sur brut")
        .expect("ligne");
    assert_eq!(brut.assiette, Some(47_000));
    assert_eq!(brut.taux, Some(Decimal::from(3)));
    verifier_coherence(&bulletin);
}

#[test]
fn chaque_rubrique_est_arrondie_une_seule_fois_au_plus_proche() {
    // 333,33 × 7,5 % = 24,99975 → 25,00 ; 0,5 centime va au supérieur.
    let mut paye = permanent(33_333);
    paye.rubriques = vec![rubrique("Prime", Nature::Gain, sur_base("7.5"))];
    assert_eq!(payer(vec![paye]).brut, 33_333 + 2_500);
    let mut demi = permanent(10);
    demi.rubriques = vec![rubrique("Prime", Nature::Gain, sur_base("5"))];
    assert_eq!(payer(vec![demi]).brut, 11);

    // Franc congolais : aucune décimale, même après prorata.
    let mut francs = contrat("2026-12-10", None, 1_000_000);
    francs.devise = Devise::Cdf;
    francs.rubriques = vec![rubrique("Retenue", Nature::Retenue, sur_base("3.3333"))];
    let bulletin = payer(vec![francs]);
    assert_eq!(bulletin.base, 709_677);
    assert_eq!(bulletin.retenues, 23_656);
}

#[test]
fn un_montant_fixe_n_est_pas_proratise_mais_un_pourcentage_suit_la_base_due() {
    let mut embauche = contrat("2026-12-17", None, 62_000);
    embauche.rubriques = vec![
        rubrique("Transport", Nature::Gain, Valeur::Fixe(2_000)),
        rubrique("Prime", Nature::Gain, sur_base("10")),
    ];
    let bulletin = payer(vec![embauche]);
    assert_eq!(bulletin.base, 30_000);
    assert_eq!(bulletin.brut, 30_000 + 2_000 + 3_000);
}

#[test]
fn seules_les_rubriques_en_vigueur_dans_le_mois_s_appliquent() {
    let mut paye = permanent(40_000);
    let mut finie = rubrique("Finie", Nature::Gain, Valeur::Fixe(1));
    finie.effet_au = Some(jour("2026-11-30"));
    let mut future = rubrique("Future", Nature::Gain, Valeur::Fixe(10));
    future.effet_du = jour("2027-01-01");
    let mut du_mois = rubrique("Du mois", Nature::Gain, Valeur::Fixe(100));
    (du_mois.effet_du, du_mois.effet_au) = (jour("2026-12-31"), Some(jour("2026-12-31")));
    paye.rubriques = vec![finie, future, du_mois];
    assert_eq!(payer(vec![paye]).brut, 40_100);
}

#[test]
fn une_rubrique_ne_compte_qu_une_fois_avec_sa_derniere_valeur() {
    let ancienne = Rubrique {
        effet_au: Some(jour("2026-12-14")),
        ..rubrique("Retenue", Nature::Retenue, sur_base("5"))
    };
    let nouvelle = Rubrique {
        effet_du: jour("2026-12-15"),
        effet_au: None,
        valeur: Some(sur_base("6")),
        ..ancienne.clone()
    };
    let mut paye = permanent(40_000);
    paye.rubriques = vec![nouvelle.clone(), ancienne.clone()];
    assert_eq!(payer(vec![paye]).retenues, 2_400);

    // Même rubrique sur deux contrats du mois : une retenue, sur la base totale.
    let mut premier = contrat("2024-09-01", Some("2026-12-14"), 40_000);
    premier.rubriques = vec![ancienne];
    let mut second = contrat("2026-12-15", None, 40_000);
    second.rubriques = vec![nouvelle];
    let bulletin = payer(vec![premier, second]);
    assert_eq!((bulletin.base, bulletin.retenues), (40_000, 2_400));
}

#[test]
fn les_avances_sont_retenues_de_la_plus_ancienne_a_la_plus_recente_sans_depasser_le_net() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.avances = vec![avance("2026-12-05", 30_000), avance("2026-11-02", 25_000)];
    let bulletin = calculer(decembre(), &paye, false).expect("bulletin");
    let retenues: Vec<(Option<Uuid>, i64)> = bulletin
        .lignes
        .iter()
        .filter(|ligne| ligne.nature == NatureLigne::Avance)
        .map(|ligne| (ligne.avance, ligne.montant))
        .collect();
    assert_eq!(
        retenues,
        [
            (Some(paye.avances[1].id), 25_000),
            (Some(paye.avances[0].id), 15_000)
        ]
    );
    assert_eq!((bulletin.avances, bulletin.net), (40_000, 0));
    assert_eq!(
        bulletin.remarques,
        [Remarque::AvancePlafonnee {
            motif: "Soins".into()
        }]
    );
    verifier_coherence(&bulletin);
}

#[test]
fn une_avance_etalee_ne_retient_que_la_part_du_cycle() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.avances = vec![Avance {
        par_cycle: Some(5_000),
        ..avance("2026-11-02", 12_000)
    }];
    let bulletin = calculer(decembre(), &paye, false).expect("bulletin");
    assert_eq!(bulletin.avances, 5_000);
    assert!(bulletin.remarques.is_empty(), "l'étalement est voulu");
    let ligne = bulletin.lignes.last().expect("ligne");
    assert_eq!(ligne.libelle, "Avance du 02/11/2026");
    assert_eq!(
        ligne.note.as_deref(),
        Some("Soins ; reste dû 70,00\u{a0}USD")
    );

    paye.avances[0].reste = 3_000;
    let bulletin = calculer(decembre(), &paye, false).expect("bulletin");
    assert_eq!(bulletin.avances, 3_000);
    assert_eq!(
        bulletin.lignes.last().and_then(|ligne| ligne.note.clone()),
        Some("Soins ; avance soldée".into())
    );
}

#[test]
fn une_avance_dans_une_autre_devise_n_est_pas_retenue_mais_signalee() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.avances = vec![Avance {
        devise: Devise::Cdf,
        ..avance("2026-11-02", 12_000)
    }];
    let bulletin = calculer(decembre(), &paye, false).expect("bulletin");
    assert_eq!((bulletin.avances, bulletin.net), (0, 40_000));
    assert!(matches!(
        bulletin.remarques.as_slice(),
        [Remarque::AvanceAutreDevise {
            devise: Devise::Cdf,
            ..
        }]
    ));
}

#[test]
fn des_retenues_superieures_au_brut_sont_une_anomalie_jamais_un_net_negatif() {
    let mut paye = permanent(40_000);
    paye.rubriques = vec![rubrique(
        "Retenue fixe",
        Nature::Retenue,
        Valeur::Fixe(40_001),
    )];
    assert_eq!(
        anomalies(vec![paye.clone()]),
        [Anomalie::NetNegatif {
            devise: Devise::Usd,
            brut: 40_000,
            retenues: 40_001
        }]
    );
    paye.rubriques[0].valeur = Some(Valeur::Fixe(40_000));
    assert_eq!(payer(vec![paye]).net, 0, "un net nul reste permis");
}

#[test]
fn les_contrats_inexploitables_bloquent_au_lieu_d_etre_devines() {
    assert_eq!(anomalies(vec![]), [Anomalie::SansContrat]);
    assert_eq!(
        anomalies(vec![contrat("2027-01-01", None, 40_000)]),
        [Anomalie::SansContrat]
    );
    let mut suspendu = permanent(40_000);
    suspendu.etat = EtatContrat::Suspendu;
    assert_eq!(anomalies(vec![suspendu]), [Anomalie::ContratSuspendu]);
    let mut sans_fin = permanent(40_000);
    sans_fin.etat = EtatContrat::Termine;
    assert_eq!(anomalies(vec![sans_fin]), [Anomalie::ContratSansDateDeFin]);
    assert_eq!(
        anomalies(vec![
            contrat("2024-09-01", Some("2026-12-20"), 40_000),
            contrat("2026-12-15", None, 40_000)
        ]),
        [Anomalie::ContratsChevauchants]
    );
    let mut francs = contrat("2026-12-16", None, 1_000_000);
    francs.devise = Devise::Cdf;
    assert_eq!(
        anomalies(vec![
            contrat("2024-09-01", Some("2026-12-15"), 40_000),
            francs
        ]),
        [Anomalie::DevisesMultiples]
    );
    let mut revise = permanent(40_000);
    revise.revisions = vec![Revision {
        devise: Devise::Cdf,
        ..revision("2026-12-10", 900_000)
    }];
    assert_eq!(
        anomalies(vec![revise]),
        [Anomalie::RevisionAutreDevise {
            effet: jour("2026-12-10")
        }]
    );
}

#[test]
fn les_rubriques_inexploitables_sont_toutes_signalees() {
    let mut paye = permanent(40_000);
    paye.rubriques = vec![
        Rubrique {
            valeur: None,
            ..rubrique("Logement", Nature::Gain, Valeur::Fixe(0))
        },
        rubrique("Circulaire", Nature::Gain, sur_brut("10")),
    ];
    let signalees = anomalies(vec![paye]);
    assert_eq!(signalees.len(), 2);
    assert!(signalees.contains(&Anomalie::RubriqueSansMontant {
        libelle: "Logement".into()
    }));
    assert!(signalees.contains(&Anomalie::GainSurBrut {
        libelle: "Circulaire".into()
    }));
}

#[test]
fn un_montant_hors_limite_ne_deborde_pas() {
    let mut paye = permanent(i64::MAX);
    assert_eq!(payer(vec![paye.clone()]).base, i64::MAX);
    paye.rubriques = vec![rubrique("Prime", Nature::Gain, Valeur::Fixe(1))];
    assert_eq!(anomalies(vec![paye]), [Anomalie::MontantHorsLimite]);
}

/// Mois dont l'école a indiqué les jours de travail.
fn decembre_travaille(jours: &str) -> Periode {
    Periode {
        jours_de_travail: Some(jours.parse().expect("jours")),
        ..decembre()
    }
}

/// Paie de décembre, 26 jours de travail, avec ces absences.
fn absent(contrat: Contrat, jours: &[&str]) -> Bulletin {
    let mut paye = employe(vec![contrat]);
    paye.absences = jours
        .iter()
        .map(|jours| jours.parse().expect("jours"))
        .collect();
    let bulletin = calculer(decembre_travaille("26"), &paye, false).expect("bulletin");
    verifier_coherence(&bulletin);
    bulletin
}

fn ligne_absence(bulletin: &Bulletin) -> &Ligne {
    bulletin
        .lignes
        .iter()
        .find(|ligne| ligne.nature == NatureLigne::Absence)
        .expect("ligne d'absence")
}

#[test]
fn une_absence_non_payee_retient_sa_part_des_jours_de_travail() {
    let bulletin = absent(permanent(40_000), &["2"]);
    // 400,00 × 2 / 26 = 30,769… → 30,77.
    let ligne = ligne_absence(&bulletin);
    assert_eq!((ligne.montant, bulletin.net), (3_077, 36_923));
    assert_eq!(
        (ligne.quantite, ligne.assiette),
        (Some(Decimal::TWO), Some(40_000))
    );
    assert_eq!(ligne.libelle, "Absences non payées");
    assert_eq!(
        ligne.note.as_deref(),
        Some("Sur 26 jours de travail, salaire mensuel 400,00\u{a0}USD")
    );
    assert_eq!(bulletin.base, 40_000, "le salaire de base reste entier");
    assert_eq!(
        bulletin.lignes[1], *ligne,
        "juste sous le salaire qu'elle diminue"
    );
}

#[test]
fn une_demi_journee_compte_pour_moitie_et_plusieurs_absences_s_arrondissent_une_fois() {
    // 400,00 × 0,5 / 26 = 7,692… → 7,69.
    assert_eq!(
        ligne_absence(&absent(permanent(40_000), &["0.5"])).montant,
        769
    );
    // Trois demi-journées : 23,08 en une ligne, pas trois fois 7,69 (23,07).
    let bulletin = absent(permanent(40_000), &["0.5", "0.5", "0.5"]);
    let ligne = ligne_absence(&bulletin);
    assert_eq!((ligne.montant, ligne.quantite), (2_308, "1.5".parse().ok()));
}

#[test]
fn une_absence_ne_retient_jamais_plus_que_le_salaire_de_base() {
    assert_eq!(absent(permanent(40_000), &["26"]).net, 0, "mois entier");
    let mut paye = permanent(40_000);
    paye.rubriques = vec![rubrique("Prime", Nature::Gain, Valeur::Fixe(5_000))];
    let bulletin = absent(paye, &["20", "11"]);
    assert_eq!(ligne_absence(&bulletin).montant, 40_000);
    assert_eq!((bulletin.brut, bulletin.net), (5_000, 5_000));
    assert!(
        ligne_absence(&bulletin)
            .note
            .as_ref()
            .is_some_and(|note| note.ends_with(" ; limitée au salaire de base"))
    );
}

#[test]
fn une_absence_en_francs_n_a_pas_de_centimes() {
    let mut francs = permanent(1_000_000);
    francs.devise = Devise::Cdf;
    // 1 000 000 × 1,5 / 26 = 57 692,307… → 57 692 francs.
    let bulletin = absent(francs, &["1.5"]);
    assert_eq!(
        (ligne_absence(&bulletin).montant, bulletin.net),
        (57_692, 942_308)
    );
}

#[test]
fn un_pourcentage_du_brut_suit_l_absence_et_celui_de_la_base_suit_le_salaire() {
    let mut paye = permanent(40_000);
    paye.rubriques = vec![
        rubrique("Prime", Nature::Gain, sur_base("10")),
        rubrique("Retenue sur brut", Nature::Retenue, sur_brut("5")),
        rubrique("Contribution", Nature::Patronale, sur_brut("10")),
    ];
    let bulletin = absent(paye, &["2"]);
    // 400,00 − 30,77 + 40,00 = 409,23 ; 5 % = 20,46 ; 10 % = 40,92.
    assert_eq!(bulletin.brut, 40_923);
    assert_eq!((bulletin.retenues, bulletin.patronal), (2_046, 4_092));
    assert_eq!(bulletin.net, 38_877);
}

#[test]
fn un_jour_d_absence_vaut_autant_pour_qui_arrive_en_cours_de_mois() {
    // 620,00 × 15 / 31 = 300,00 dus ; un jour vaut toujours 620,00 / 26.
    let embauche = contrat("2026-12-17", None, 62_000);
    let bulletin = absent(embauche.clone(), &["1"]);
    assert_eq!(bulletin.base, 30_000);
    assert_eq!(ligne_absence(&bulletin).montant, 2_385);
    assert_eq!(ligne_absence(&bulletin).assiette, Some(62_000));
    // Treize jours vaudraient 310,00 : la retenue s'arrête à ce qui est dû.
    assert_eq!(absent(embauche, &["13"]).net, 0);

    // Révisé en cours de mois : le salaire moyen du mois, celui de la base.
    let mut revise = permanent(40_000);
    revise.revisions = vec![revision("2026-12-15", 45_000)];
    assert_eq!(
        ligne_absence(&absent(revise, &["1"])).assiette,
        Some(42_742)
    );
}

#[test]
fn une_absence_sans_jours_de_travail_bloque_au_lieu_d_etre_devinee() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.absences = vec![Decimal::ONE];
    assert_eq!(
        calculer(decembre(), &paye, false).expect_err("anomalie"),
        [Anomalie::JoursDeTravailManquants]
    );
    paye.absences.clear();
    assert!(
        calculer(decembre(), &paye, false).is_ok(),
        "exigés seulement s'il y a une absence"
    );
}

#[test]
fn une_quantite_se_paie_au_prix_de_l_unite_et_entre_dans_le_brut() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.contrats[0].rubriques = vec![rubrique("Retenue sur brut", Nature::Retenue, sur_brut("5"))];
    paye.quantites = vec![
        Rubrique {
            motif: Some("Examens".into()),
            ..rubrique("Heures supplémentaires", Nature::Gain, par_unite(500, "6"))
        },
        rubrique("Retards", Nature::Retenue, par_unite(333, "1.5")),
    ];
    let bulletin = calculer(decembre(), &paye, false).expect("bulletin");
    verifier_coherence(&bulletin);
    assert_eq!(bulletin.brut, 40_000 + 3_000);
    // 5 % de 430,00 = 21,50 ; 1,5 × 3,33 = 4,995 → 5,00.
    assert_eq!(bulletin.retenues, 2_150 + 500);
    let heures = &bulletin.lignes[1];
    assert_eq!(
        (heures.nature, heures.quantite, heures.assiette),
        (NatureLigne::Gain, Some(Decimal::from(6)), Some(500))
    );
    assert_eq!(heures.note.as_deref(), Some("Examens"));
}

#[test]
fn une_quantite_dans_une_autre_devise_que_le_contrat_bloque() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.quantites = vec![rubrique(
        "Vacations",
        Nature::Gain,
        Valeur::ParUnite {
            prix: 5_000,
            devise: Devise::Cdf,
            quantite: Decimal::TWO,
        },
    )];
    assert_eq!(
        calculer(decembre(), &paye, false).expect_err("anomalie"),
        [Anomalie::RubriqueSansMontant {
            libelle: "Vacations".into()
        }]
    );
}

#[test]
fn une_absence_oubliee_devient_un_trop_percu_au_correctif() {
    let mut paye = employe(vec![permanent(40_000)]);
    paye.absences = vec![Decimal::TWO];
    paye.deja_regle = Some(Reglement {
        contrat: Some(Uuid::now_v7()),
        devise: Devise::Usd,
        montant: 40_000,
    });
    let bulletin = calculer(decembre_travaille("26"), &paye, true).expect("bulletin");
    verifier_coherence(&bulletin);
    assert_eq!((bulletin.net, bulletin.trop_percu), (0, 3_077));
}

fn correctif(contrats: Vec<Contrat>, deja_regle: i64) -> Bulletin {
    let mut paye = employe(contrats);
    paye.avances = vec![avance("2026-11-02", 5_000)];
    paye.deja_regle = Some(Reglement {
        contrat: Some(Uuid::now_v7()),
        devise: Devise::Usd,
        montant: deja_regle,
    });
    let bulletin = calculer(decembre(), &paye, true).expect("bulletin");
    verifier_coherence(&bulletin);
    assert_eq!(bulletin.avances, 0, "un correctif ne retient pas d'avance");
    bulletin
}

#[test]
fn un_cycle_correctif_ne_verse_que_le_complement() {
    let complement = correctif(vec![permanent(45_000)], 40_000);
    assert_eq!((complement.net, complement.trop_percu), (5_000, 0));
    assert!(complement.a_regulariser());

    let inchange = correctif(vec![permanent(40_000)], 40_000);
    assert!(!inchange.a_regulariser());

    let mut omis = employe(vec![permanent(40_000)]);
    omis.avances = vec![avance("2026-11-02", 5_000)];
    let bulletin = calculer(decembre(), &omis, true).expect("bulletin");
    assert_eq!(
        (bulletin.net, bulletin.avances),
        (40_000, 0),
        "absent du cycle d'origine"
    );
}

#[test]
fn un_trop_percu_est_chiffre_sans_net_negatif() {
    let baisse = correctif(vec![permanent(38_000)], 40_000);
    assert_eq!((baisse.net, baisse.trop_percu), (0, 2_000));
    assert!(baisse.remarques.contains(&Remarque::TropPercu));

    let sans_contrat = correctif(vec![], 40_000);
    assert_eq!((sans_contrat.brut, sans_contrat.trop_percu), (0, 40_000));
}

fn somme_convenue(montant: i64) -> Employe {
    Employe {
        exceptionnel: Some(Exceptionnel {
            montant,
            devise: Devise::Usd,
            motif: "Surveillance des examens".into(),
        }),
        // Une avance en cours n'est pas retenue sur une somme convenue.
        avances: vec![avance("2026-11-01", 5_000)],
        ..Employe::default()
    }
}

#[test]
fn une_somme_exceptionnelle_part_telle_quelle_avec_son_motif() {
    let bulletin = calculer(decembre(), &somme_convenue(12_500), false).expect("bulletin");
    assert_eq!((bulletin.contrat, bulletin.net), (None, 12_500));
    assert_eq!((bulletin.avances, bulletin.jours_couverts), (0, 0));
    assert_eq!(bulletin.lignes.len(), 1);
    assert_eq!(
        bulletin.lignes[0].note.as_deref(),
        Some("Surveillance des examens")
    );
    assert!(matches!(
        bulletin.remarques.as_slice(),
        [Remarque::VersementExceptionnel { .. }]
    ));
}

#[test]
fn un_correctif_ne_verse_que_l_ecart_d_une_somme_exceptionnelle() {
    let mut employe = somme_convenue(15_000);
    let regle = |montant| {
        Some(Reglement {
            contrat: None,
            devise: Devise::Usd,
            montant,
        })
    };
    employe.deja_regle = regle(12_500);
    let bulletin = calculer(decembre(), &employe, true).expect("bulletin");
    assert_eq!((bulletin.net, bulletin.trop_percu), (2_500, 0));
    employe.deja_regle = regle(18_000);
    let bulletin = calculer(decembre(), &employe, true).expect("bulletin");
    assert_eq!((bulletin.net, bulletin.trop_percu), (0, 3_000));
    employe.deja_regle = regle(15_000);
    let bulletin = calculer(decembre(), &employe, true).expect("bulletin");
    assert!(!bulletin.a_regulariser());
}

#[test]
fn une_somme_exceptionnelle_ne_double_pas_un_contrat() {
    let mut employe = somme_convenue(12_500);
    employe.contrats = vec![permanent(40_000)];
    assert_eq!(
        calculer(decembre(), &employe, false),
        Err(vec![Anomalie::ExceptionnelAvecContrat])
    );
}
