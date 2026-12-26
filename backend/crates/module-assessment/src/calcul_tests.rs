use super::*;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn d(texte: &str) -> Decimal {
    texte.parse().expect("décimal")
}

const TJ: u128 = 1;
const EXAMEN: u128 = 2;
const REPECHAGE: u128 = 3;
const P1: u128 = 11;
const P2: u128 = 12;
const S1: u128 = 21;
const S2: u128 = 22;

fn bareme(tj: &str, examen: &str) -> Bareme {
    Bareme {
        categories: vec![
            CategorieBareme {
                id: id(TJ),
                nature: Nature::Continu,
                maximum: d(tj),
                par_periode: Vec::new(),
            },
            CategorieBareme {
                id: id(EXAMEN),
                nature: Nature::Examen,
                maximum: d(examen),
                par_periode: Vec::new(),
            },
        ],
        absence: RegleAbsence::Exclure,
        repechage: None,
        repechage_sous: None,
    }
}

fn avec_repechage(regle: RegleRepechage) -> Bareme {
    let mut bareme = bareme("10", "20");
    bareme.categories.push(CategorieBareme {
        id: id(REPECHAGE),
        nature: Nature::Repechage,
        maximum: d("20"),
        par_periode: Vec::new(),
    });
    bareme.repechage = Some(regle);
    bareme
}

fn epreuve(periode: u128, categorie: u128, maximum: &str, poids: &str, note: Note) -> Epreuve {
    Epreuve {
        periode: id(periode),
        categorie: id(categorie),
        maximum: d(maximum),
        poids: d(poids),
        note,
    }
}

fn note(valeur: &str) -> Note {
    Note::Valeur(d(valeur))
}

fn total(resultat: &ResultatCours) -> (String, String, String) {
    let total = resultat.total.as_ref().expect("cours noté");
    (
        total.total.to_string(),
        total.maximum.to_string(),
        arrondir(total.pourcentage, 2).to_string(),
    )
}

fn cle(nom: &str, prenom: &str) -> CleAlphabetique {
    CleAlphabetique::nouvelle(nom, prenom, None, "")
}

#[test]
fn l_exemple_de_reference_donne_73_89_pour_cent() {
    // domain-model § 10.7 : N = 3 cours, dont Informatique optionnel.
    let cours = [
        ("16", "20", "2", "80.00", "32", "40"),
        ("12", "20", "1", "60.00", "12", "20"),
        ("15", "20", "1.5", "75.00", "22.5", "30"),
    ];
    let mut lignes = Vec::new();
    for (obtenus, maximum, coefficient, pourcentage, points, maximum_pondere) in cours {
        let resultat = resultat_cours(
            &bareme(maximum, "20"),
            &Etendue::periode(id(P1), Some(id(S1))),
            &[epreuve(P1, TJ, maximum, "1", note(obtenus))],
        );
        assert_eq!(
            total(&resultat),
            (obtenus.into(), maximum.into(), pourcentage.into())
        );
        let total = resultat.total.expect("cours noté");
        assert_eq!((total.total * d(coefficient)).normalize(), d(points));
        assert_eq!(
            (total.maximum * d(coefficient)).normalize(),
            d(maximum_pondere)
        );
        lignes.push((total.total, total.maximum, d(coefficient)));
    }
    let general = total_general(lignes).expect("général");
    assert_eq!(
        (general.points, general.maximum, general.cours),
        (d("66.5"), d("90"), 3)
    );
    assert_eq!(arrondir(general.pourcentage, 2).to_string(), "73.89");
    assert_eq!(
        arrondir_affichage(general.pourcentage).to_string(),
        "73.9",
        "une décimale à l'affichage"
    );
    assert_eq!(
        general.pourcentage.to_string(),
        "73.8888888888888889",
        "le pourcentage conservé n'est pas arrondi à l'affichage"
    );
}

#[test]
fn un_quatrieme_cours_optionnel_recalcule_les_totaux() {
    let general = total_general([
        (d("16"), d("20"), d("2")),
        (d("12"), d("20"), d("1")),
        (d("15"), d("20"), d("1.5")),
        (d("20"), d("20"), d("1")),
    ])
    .expect("général");
    assert_eq!((general.points, general.maximum), (d("86.5"), d("110")));
    assert_eq!(general.cours, 4);
}

#[test]
fn les_evaluations_sont_ramenees_au_maximum_au_prorata_des_poids() {
    // 12/20 (poids 1) et 45/50 (poids 3) : (0,6 + 3 × 0,9) / 4 = 0,825.
    let resultat = resultat_cours(
        &bareme("10", "20"),
        &Etendue::periode(id(P1), Some(id(S1))),
        &[
            epreuve(P1, TJ, "20", "1", note("12")),
            epreuve(P1, TJ, "50", "3", note("45")),
        ],
    );
    assert_eq!(
        total(&resultat),
        ("8.25".into(), "10".into(), "82.50".into())
    );
}

#[test]
fn des_maxima_differents_pesent_selon_leur_maximum_et_leur_coefficient() {
    // 20/20 et 20/40 à coefficient égal : 40/60, pas la moyenne simple de 75 %.
    let general =
        total_general([(d("20"), d("20"), d("1")), (d("20"), d("40"), d("1"))]).expect("général");
    assert_eq!(arrondir(general.pourcentage, 2), d("66.67"));
    // Un coefficient 2 sur le cours sur 20 rétablit le même poids.
    let general =
        total_general([(d("20"), d("20"), d("2")), (d("20"), d("40"), d("1"))]).expect("général");
    assert_eq!(general.pourcentage, d("75"));
}

#[test]
fn le_semestre_agrege_ses_periodes_et_l_examen() {
    // 7/10 + 8/10 + 13/20 = 28/40, comme dans la maquette du bulletin.
    let bareme = bareme("10", "20");
    let epreuves = [
        epreuve(P1, TJ, "10", "1", note("7")),
        epreuve(P2, TJ, "20", "1", note("16")),
        epreuve(S1, EXAMEN, "40", "1", note("26")),
    ];
    let semestre = Etendue::semestre(id(S1), vec![id(P1), id(P2)]);
    let resultat = resultat_cours(&bareme, &semestre, &epreuves);
    assert_eq!(total(&resultat), ("28".into(), "40".into(), "70.00".into()));
    let colonnes: Vec<_> = resultat
        .categories
        .iter()
        .map(|c| (c.nature, c.periode, c.points))
        .collect();
    assert_eq!(
        colonnes,
        [
            (Nature::Continu, Some(id(P1)), Some(d("7"))),
            (Nature::Continu, Some(id(P2)), Some(d("8"))),
            (Nature::Examen, None, Some(d("13"))),
        ]
    );
    // Chaque période seule ne porte que ses travaux journaliers.
    let periode = resultat_cours(&bareme, &Etendue::periode(id(P2), Some(id(S1))), &epreuves);
    assert_eq!(total(&periode), ("8".into(), "10".into(), "80.00".into()));
}

/// FR-RCP-012 : TJ1 sur 10 et TJ2 sur 20 ; l'examen du second semestre sur 40.
#[test]
fn un_maximum_peut_differer_d_une_periode_et_d_un_semestre_a_l_autre() {
    let mut regles = avec_repechage(RegleRepechage::Remplace);
    regles.categories[0].par_periode = vec![(id(P2), d("20"))];
    regles.categories[1].par_periode = vec![(id(S2), d("40"))];
    let epreuves = [
        epreuve(P1, TJ, "10", "1", note("7")),
        epreuve(P2, TJ, "10", "1", note("8")),
        epreuve(P2, EXAMEN, "20", "1", note("13")),
    ];
    // 7/10 + 16/20 + 13/20.
    let premier = Etendue::semestre(id(S1), vec![id(P1), id(P2)]);
    let resultat = resultat_cours(&regles, &premier, &epreuves);
    assert_eq!(total(&resultat), ("36".into(), "50".into(), "72.00".into()));
    let maxima: Vec<_> = resultat.categories.iter().map(|c| c.maximum).collect();
    assert_eq!(maxima, [d("10"), d("20"), d("20")]);
    // La période seule garde le sien, et la première n'a pas bougé.
    let seule = |periode| {
        let etendue = Etendue::periode(id(periode), Some(id(S1)));
        resultat_cours(&regles, &etendue, &epreuves[..2])
    };
    assert_eq!(total(&seule(P1)).1, "10");
    assert_eq!(total(&seule(P2)).1, "20");

    // Le repêchage suit le maximum de l'examen qu'il remplace.
    let second = Etendue::semestre(id(S2), Vec::new());
    let epreuves = [
        epreuve(S2, TJ, "10", "1", note("5")),
        epreuve(S2, EXAMEN, "20", "1", note("6")),
        epreuve(S2, REPECHAGE, "20", "1", note("15")),
    ];
    let resultat = resultat_cours(&regles, &second, &epreuves);
    assert_eq!(total(&resultat), ("35".into(), "50".into(), "70.00".into()));
    let avant = resultat.avant_repechage.expect("total initial");
    assert_eq!((avant.total, avant.maximum), (d("17"), d("50")));
    let repechage = resultat.categories.last().expect("repêchage");
    assert_eq!(
        (repechage.points, repechage.maximum),
        (Some(d("30")), d("40"))
    );
}

#[test]
fn l_examen_rattache_a_une_periode_compte_une_seule_fois_au_semestre() {
    let bareme = bareme("10", "20");
    let epreuves = [
        epreuve(P1, TJ, "10", "1", note("5")),
        epreuve(P2, TJ, "10", "1", note("5")),
        epreuve(P2, EXAMEN, "20", "1", note("10")),
        epreuve(S1, EXAMEN, "20", "1", note("20")),
    ];
    let semestre = Etendue::semestre(id(S1), vec![id(P1), id(P2)]);
    // Deux épreuves d'examen : 15/20, le maximum du semestre reste 40.
    assert_eq!(
        total(&resultat_cours(&bareme, &semestre, &epreuves)),
        ("25".into(), "40".into(), "62.50".into())
    );
}

#[test]
fn une_colonne_attendue_sans_evaluation_est_signalee_et_non_comptee() {
    let semestre = Etendue::semestre(id(S1), vec![id(P1), id(P2)]);
    let resultat = resultat_cours(
        &bareme("10", "20"),
        &semestre,
        &[epreuve(P1, TJ, "10", "1", note("9"))],
    );
    assert_eq!(total(&resultat), ("9".into(), "10".into(), "90.00".into()));
    let vides: Vec<_> = resultat
        .categories
        .iter()
        .filter(|c| c.epreuves == 0)
        .map(|c| (c.nature, c.points, c.retenue))
        .collect();
    assert_eq!(
        vides,
        [
            (Nature::Continu, None, false),
            (Nature::Examen, None, false)
        ]
    );
}

#[test]
fn un_semestre_sans_periode_interne_porte_ses_travaux_journaliers() {
    let trimestre = Etendue::semestre(id(S1), Vec::new());
    let resultat = resultat_cours(
        &bareme("10", "20"),
        &trimestre,
        &[
            epreuve(S1, TJ, "10", "1", note("6")),
            epreuve(S1, EXAMEN, "20", "1", note("12")),
        ],
    );
    assert_eq!(total(&resultat), ("18".into(), "30".into(), "60.00".into()));
    assert_eq!(resultat.categories.len(), 2, "aucune colonne en double");
}

#[test]
fn une_note_manquante_est_signalee_et_jamais_comptee_comme_zero() {
    let resultat = resultat_cours(
        &bareme("10", "20"),
        &Etendue::periode(id(P1), Some(id(S1))),
        &[
            epreuve(P1, TJ, "20", "1", note("16")),
            epreuve(P1, TJ, "20", "1", Note::Manquante),
        ],
    );
    assert_eq!(total(&resultat), ("8".into(), "10".into(), "80.00".into()));
    assert_eq!((resultat.manquantes, resultat.absences), (1, 0));
}

#[test]
fn une_absence_est_neutralisee_ou_vaut_zero_selon_la_regle() {
    let epreuves = [
        epreuve(P1, TJ, "20", "1", note("16")),
        epreuve(P1, TJ, "20", "1", Note::Absent),
    ];
    let mut regles = bareme("10", "20");
    let neutralisee = resultat_cours(&regles, &Etendue::periode(id(P1), Some(id(S1))), &epreuves);
    assert_eq!(total(&neutralisee).0, "8");
    regles.absence = RegleAbsence::Zero;
    let zero = resultat_cours(&regles, &Etendue::periode(id(P1), Some(id(S1))), &epreuves);
    assert_eq!(total(&zero).0, "4");
    for resultat in [neutralisee, zero] {
        assert_eq!((resultat.manquantes, resultat.absences), (0, 1));
    }
}

#[test]
fn un_zero_saisi_compte_contrairement_a_une_absence() {
    let calculer = |note: Note| {
        resultat_cours(
            &bareme("10", "20"),
            &Etendue::periode(id(P1), Some(id(S1))),
            &[epreuve(P1, TJ, "20", "1", note)],
        )
    };
    let zero = calculer(note("0"));
    assert_eq!(total(&zero), ("0".into(), "10".into(), "0.00".into()));
    assert_eq!(calculer(Note::Absent).total, None);
    assert_eq!(calculer(Note::Manquante).total, None);
}

#[test]
fn un_cours_sans_note_sort_du_total_general() {
    assert_eq!(total_general([]), None);
    let sans_note = resultat_cours(
        &bareme("10", "20"),
        &Etendue::periode(id(P1), Some(id(S1))),
        &[],
    );
    assert_eq!(sans_note.total, None);
    assert_eq!(sans_note.categories.len(), 1, "colonne attendue, vide");
}

#[test]
fn le_repechage_est_ignore_s_il_est_desactive() {
    let mut regles = avec_repechage(RegleRepechage::Remplace);
    regles.repechage = None;
    let epreuves = [
        epreuve(S1, EXAMEN, "20", "1", note("6")),
        epreuve(S1, REPECHAGE, "20", "1", note("18")),
    ];
    let semestre = Etendue::semestre(id(S1), vec![id(P1)]);
    let resultat = resultat_cours(&regles, &semestre, &epreuves);
    assert_eq!(total(&resultat).0, "6");
    assert!(
        resultat
            .categories
            .iter()
            .all(|c| c.nature != Nature::Repechage),
        "aucune colonne de repêchage"
    );
}

#[test]
fn le_repechage_ne_concerne_que_les_eleves_eligibles() {
    let etendue = Etendue::semestre(id(S1), Vec::new());
    // 5/10 aux travaux journaliers et `examen`/20, puis 18/20 au repêchage.
    let calculer = |seuil: Option<&str>, examen: Note| {
        let mut regles = avec_repechage(RegleRepechage::Meilleure);
        regles.repechage_sous = seuil.map(d);
        let epreuves = [
            epreuve(S1, TJ, "10", "1", note("5")),
            epreuve(S1, EXAMEN, "20", "1", examen),
            epreuve(S1, REPECHAGE, "20", "1", note("18")),
        ];
        resultat_cours(&regles, &etendue, &epreuves)
    };
    let repeche = |resultat: &ResultatCours| {
        let colonne = resultat
            .categories
            .iter()
            .any(|c| c.nature == Nature::Repechage);
        assert_eq!(colonne, resultat.avant_repechage.is_some());
        assert_eq!(colonne, !resultat.repechage_ferme);
        colonne
    };
    // 15/30 avant repêchage, soit exactement 50 %.
    assert!(repeche(&calculer(None, note("10"))), "aucune règle réglée");
    assert!(repeche(&calculer(Some("50.01"), note("10"))));
    let refuse = calculer(Some("50"), note("10"));
    assert!(
        !repeche(&refuse),
        "le seuil atteint n'ouvre pas de repêchage"
    );
    assert_eq!(total(&refuse), ("15".into(), "30".into(), "50.00".into()));
    // Absent à l'examen : 50 % des travaux journaliers ne jugent pas le cours.
    assert!(repeche(&calculer(Some("50"), Note::Absent)));
}

#[test]
fn le_repechage_actif_rectifie_l_examen_sans_changer_le_maximum() {
    let semestre = Etendue::semestre(id(S1), vec![id(P1)]);
    let epreuves = |repechage: Note| {
        [
            epreuve(P1, TJ, "10", "1", note("5")),
            epreuve(S1, EXAMEN, "20", "1", note("8")),
            epreuve(S1, REPECHAGE, "20", "1", repechage),
        ]
    };
    let meilleure = avec_repechage(RegleRepechage::Meilleure);
    let reussi = resultat_cours(&meilleure, &semestre, &epreuves(note("14")));
    assert_eq!(total(&reussi), ("19".into(), "30".into(), "63.33".into()));
    let avant = reussi.avant_repechage.expect("total initial conservé");
    assert_eq!((avant.total, avant.maximum), (d("13"), d("30")));

    // Moins bon que l'examen : la règle décide.
    let garde = resultat_cours(&meilleure, &semestre, &epreuves(note("4")));
    assert_eq!(total(&garde).0, "13");
    assert_eq!(garde.avant_repechage, None);
    let remplace = avec_repechage(RegleRepechage::Remplace);
    let baisse = resultat_cours(&remplace, &semestre, &epreuves(note("4")));
    assert_eq!(total(&baisse).0, "9");

    // Absent ou non concerné par le repêchage : rien ne change, rien ne manque.
    for sans in [Note::Absent, Note::Manquante] {
        let resultat = resultat_cours(&remplace, &semestre, &epreuves(sans));
        assert_eq!(total(&resultat).0, "13");
        assert_eq!((resultat.manquantes, resultat.absences), (0, 0));
    }
}

#[test]
fn les_ex_aequo_suivent_nom_prenom_post_nom_sans_casse_ni_accents() {
    let cles = [
        CleAlphabetique::nouvelle("Mbuyi", "Élodie", Some("wa"), "3"),
        CleAlphabetique::nouvelle("MBUYI", "elodie", Some("Kasongo"), "2"),
        CleAlphabetique::nouvelle("Mbuyi", "Benoît", Some("Zola"), "1"),
        CleAlphabetique::nouvelle("Âne", "Zoé", None, "4"),
        CleAlphabetique::nouvelle("Zola", "Aline", None, "5"),
    ];
    let candidats: Vec<_> = cles
        .iter()
        .zip(["70", "70", "70", "70", "70.1"])
        .map(|(cle, pourcentage)| (Some(d(pourcentage)), cle))
        .collect();
    // Zola devant au pourcentage ; puis Âne, Mbuyi Benoît, Mbuyi Élodie Kasongo, wa.
    assert_eq!(
        classer(&candidats),
        [Some(5), Some(4), Some(3), Some(2), Some(1)]
    );
}

#[test]
fn deux_fractions_egales_sont_ex_aequo_quel_que_soit_le_chemin() {
    // 1/3 + 2/3 d'un côté, 1/2 + 1/2 de l'autre : le même 50 %.
    let resultat = |notes: [(&str, &str); 2]| {
        let epreuves: Vec<_> = notes
            .iter()
            .map(|(obtenus, maximum)| epreuve(P1, TJ, maximum, "1", note(obtenus)))
            .collect();
        resultat_cours(
            &bareme("7", "20"),
            &Etendue::periode(id(P1), Some(id(S1))),
            &epreuves,
        )
        .total
        .expect("noté")
        .pourcentage
    };
    let (tiers, demis) = (
        resultat([("1", "3"), ("2", "3")]),
        resultat([("1", "2"), ("1", "2")]),
    );
    assert_eq!(comparable(tiers), comparable(demis));
    let (zola, abena) = (cle("Zola", "Aline"), cle("Abena", "Paul"));
    assert_eq!(
        classer(&[(Some(tiers), &zola), (Some(demis), &abena)]),
        [Some(2), Some(1)]
    );
}

#[test]
fn un_eleve_sans_resultat_n_est_pas_classe() {
    let (a, b) = (cle("Abena", "Paul"), cle("Zola", "Aline"));
    assert_eq!(classer(&[(None, &a), (Some(d("12")), &b)]), [None, Some(1)]);
    assert_eq!(classer(&[]), Vec::<Option<i32>>::new());
}

#[test]
fn l_arrondi_d_affichage_est_au_demi_superieur() {
    for (exact, affiche) in [
        ("73.8888888888888889", "73.9"),
        ("73.85", "73.9"),
        ("73.8499999999999999999", "73.9"),
        ("73.8499", "73.8"),
        ("100", "100.0"),
        ("0", "0.0"),
    ] {
        assert_eq!(arrondir_affichage(d(exact)).to_string(), affiche, "{exact}");
    }
}

#[test]
fn les_statistiques_repartissent_chaque_valeur_une_seule_fois() {
    let bornes: Vec<_> = ["0", "50", "70", "100"].map(d).into();
    let valeurs: Vec<_> = ["0", "49.99", "50", "70", "100"].map(d).into();
    let stats = statistiques(&valeurs, &bornes).expect("statistiques");
    assert_eq!(stats.repartition, [2, 1, 2]);
    assert_eq!(stats.effectif, 5);
    assert_eq!((stats.minimum, stats.maximum), (d("0"), d("100")));
    assert_eq!(stats.moyenne, d("53.998"));
    assert_eq!(statistiques(&[], &bornes), None);
}

fn jour(jour: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, jour).expect("date")
}

fn eleve(numero: u128, nom: &str, entree: u32) -> EleveClasse {
    EleveClasse {
        inscription: id(numero),
        cle: cle(nom, "Aline"),
        entree: jour(entree),
    }
}

fn evaluation(numero: u128, cours: u128, date: u32) -> EvaluationClasse {
    EvaluationClasse {
        id: id(numero),
        cours: id(cours),
        periode: id(P1),
        categorie: id(TJ),
        maximum: d("20"),
        poids: d("1"),
        date: jour(date),
    }
}

fn note_classe(inscription: u128, evaluation: u128, cours: u128, valeur: Note) -> NoteClasse {
    NoteClasse {
        inscription: id(inscription),
        evaluation: id(evaluation),
        cours: id(cours),
        epreuve: epreuve(P1, TJ, "20", "1", valeur),
    }
}

fn cours(numero: u128, coefficient: &str) -> CoursClasse {
    CoursClasse {
        id: id(numero),
        coefficient: d(coefficient),
        bareme: Some(bareme("20", "20")),
    }
}

#[test]
fn une_classe_d_un_seul_eleve_est_classee_premiere() {
    let classe = Classe {
        cours: vec![cours(100, "2")],
        eleves: vec![eleve(1, "Kabila", 1)],
        evaluations: vec![evaluation(500, 100, 5)],
        notes: vec![note_classe(1, 500, 100, note("11"))],
    };
    let lignes = calculer_classe(&classe, &Etendue::periode(id(P1), Some(id(S1))));
    assert_eq!(lignes[0].rang, Some(1));
    let classement = classer_classe(&classe.eleves, &lignes);
    assert_eq!(classement[0].rang, Some(1));
    let general = classement[0].general.as_ref().expect("général");
    assert_eq!(general.pourcentage, d("55"));
}

#[test]
fn les_notes_attendues_dependent_de_la_date_d_entree() {
    let classe = Classe {
        cours: vec![cours(100, "1")],
        eleves: vec![eleve(1, "Kabila", 1), eleve(2, "Mbuyi", 10)],
        evaluations: vec![evaluation(500, 100, 5), evaluation(501, 100, 12)],
        notes: vec![note_classe(1, 500, 100, note("10"))],
    };
    let lignes = calculer_classe(&classe, &Etendue::periode(id(P1), Some(id(S1))));
    assert_eq!(
        lignes[0].resultat.manquantes, 1,
        "présent aux deux, une seule note"
    );
    assert_eq!(
        lignes[1].resultat.manquantes, 1,
        "seule l'épreuve postérieure à l'entrée est attendue"
    );
    assert_eq!(lignes[1].resultat.total, None);
}

#[test]
fn les_notes_de_l_ancienne_classe_suivent_l_eleve() {
    // L'élève 2 arrive le 10 avec une note obtenue dans son ancienne classe
    // (évaluation 900, inconnue de la classe actuelle).
    let classe = Classe {
        cours: vec![cours(100, "1")],
        eleves: vec![eleve(2, "Mbuyi", 10)],
        evaluations: vec![evaluation(500, 100, 5)],
        notes: vec![note_classe(2, 900, 100, note("15"))],
    };
    let ligne = &calculer_classe(&classe, &Etendue::periode(id(P1), Some(id(S1))))[0];
    assert_eq!(total(&ligne.resultat).0, "15");
    assert_eq!(ligne.resultat.manquantes, 0);
}

#[test]
fn un_cours_sans_bareme_n_est_pas_calcule() {
    let mut sans_bareme = cours(100, "1");
    sans_bareme.bareme = None;
    let classe = Classe {
        cours: vec![sans_bareme],
        eleves: vec![eleve(1, "Kabila", 1)],
        evaluations: vec![evaluation(500, 100, 5)],
        notes: vec![note_classe(1, 500, 100, note("10"))],
    };
    assert!(calculer_classe(&classe, &Etendue::periode(id(P1), Some(id(S1)))).is_empty());
}

/// 60 élèves × 15 cours × 6 évaluations : 5 400 notes.
fn grande_classe() -> Classe {
    let mut classe = Classe::default();
    for numero in 0..15_u128 {
        classe.cours.push(cours(1_000 + numero, "1.5"));
        for rang in 0..6_u128 {
            classe
                .evaluations
                .push(evaluation(2_000 + numero * 10 + rang, 1_000 + numero, 5));
        }
    }
    for numero in 0..60_u128 {
        classe.eleves.push(eleve(
            10_000 + numero,
            &format!("Nom {:02}", 59 - numero),
            1,
        ));
        for evaluation in &classe.evaluations {
            let obtenus = (numero * 7 + evaluation.id.as_u128() * 3) % 21;
            classe.notes.push(NoteClasse {
                inscription: id(10_000 + numero),
                evaluation: evaluation.id,
                cours: evaluation.cours,
                epreuve: epreuve(P1, TJ, "20", "1", note(&obtenus.to_string())),
            });
        }
    }
    classe
}

#[test]
fn une_grande_classe_se_calcule_vite_et_de_facon_deterministe() {
    let mut classe = grande_classe();
    assert_eq!(classe.notes.len(), 5_400);
    let debut = std::time::Instant::now();
    let lignes = calculer_classe(&classe, &Etendue::periode(id(P1), Some(id(S1))));
    let classement = classer_classe(&classe.eleves, &lignes);
    let duree = debut.elapsed();
    println!("calcul de 60 × 15 × 6 : {duree:?}");
    assert_eq!(lignes.len(), 900);
    let mut rangs: Vec<_> = classement.iter().filter_map(|c| c.rang).collect();
    rangs.sort_unstable();
    assert_eq!(rangs, (1..=60).collect::<Vec<_>>(), "un rang par élève");
    // L'ordre de lecture des notes ne change rien.
    classe.notes.reverse();
    classe.evaluations.reverse();
    assert_eq!(
        classer_classe(
            &classe.eleves,
            &calculer_classe(&classe, &Etendue::periode(id(P1), Some(id(S1))))
        ),
        classement
    );
    assert!(duree.as_millis() < 2_000, "calcul trop lent : {duree:?}");
}
