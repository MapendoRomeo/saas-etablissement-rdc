# Format de référence du bulletin RDC v1 — design

| Élément | Valeur |
|---|---|
| Statut | **Format de référence v1 adopté par délégation du Product Owner (2026-10-17)** |
| Code | `RDC-REF-V1` |
| Version | 1.0 |
| Phase | Anticipation de la Phase 5 (UX/UI), demandée pendant la Phase 3 |
| Portée | Bulletin semestriel et synthèse annuelle, impression A4, web et mobile |
| Règle | **Aucun code de production.** Maquettes conceptuelles uniquement |

> **Décision PO du 2026-10-17** : en l'absence de spécimen officiel, le Product
> Owner a délégué le choix du format. `RDC-REF-V1` est donc la **référence interne
> versionnée** du produit ; il ne constitue pas une certification de l'autorité
> éducative. Si un spécimen officiel est fourni ultérieurement, il donnera lieu à
> `RDC-REF-V2` : les bulletins déjà publiés restent reproduits avec leur version
> d'origine, sans réécriture rétroactive. Les données de l'élève ci-dessous sont
> **fictives** et servent uniquement à illustrer le rendu.

---

## 1. Objectifs de design

1. **Conformité** : reprendre la structure du bulletin officiel RDC (en-tête,
   identité, branches, semestres, totaux, décision, signatures).
2. **Adaptativité** : afficher exactement les cours de la classe — obligatoires et
   optionnels — sans ligne vide ni liste codée en dur.
3. **Lisibilité** : un bulletin compréhensible par un parent, un élève et
   l'administration, y compris en noir et blanc.
4. **Traçabilité** : rendre visibles les coefficients, les totaux pondérés et la
   règle de classement utilisés.
5. **Sécurité** : distinguer un brouillon d'un bulletin publié et permettre une
   vérification d'authenticité sans exposer de données inutiles.
6. **Parité** : le même contenu sur papier, web, Android et iOS ; seule la mise en
   page s'adapte au support.

### Invariants de rendu

- N = nombre de `ClassSubject` actives de la classe ; **aucun maximum ni minimum
  de lignes n'est supposé**.
- Les cours optionnels sont affichés comme les autres cours, avec un marqueur.
- Le coefficient affiché est le **coefficient effectif** (surcharge de classe sinon
  coefficient de l'offre).
- Le pourcentage est calculé **sans arrondi intermédiaire** et affiché avec **une
  seule décimale**, séparateur décimal français (virgule).
- Les ex æquo sont classés par **ordre alphabétique** (nom, prénom, post-nom).
- Une note manquante s'affiche « — » et déclenche une anomalie ; elle n'est jamais
  transformée en zéro.
- Un bulletin non publié porte le filigrane **BROUILLON** et n'est pas signé.
- Le format est **versionné** (`RDC-REF-V1`) ; un bulletin publié conserve sa
  version de template et son snapshot.
- Le **repêchage** n'apparaît que s'il est activé dans le schéma d'évaluation de
  l'année ; sinon, aucune colonne vide n'est affichée.

### 1.1 Décisions figées du format `RDC-REF-V1`

| Sujet | Décision v1 |
|---|---|
| Support | A4 portrait, marges 10–12 mm, noir et blanc, tableau à 8–9 pt |
| Disposition | Semestres empilés (variante A) ; en-tête et colonnes répétés si pagination |
| Colonnes | Cours, Max, TJ1, TJ2, Examen, Total, %, Coefficient, Points pondérés, Max pondéré |
| Cours optionnels | Inclus dans N et dans tous les totaux ; suffixe `(O)` + légende |
| Maxima par défaut | 10 / 10 / 20 / 40 par semestre ; variantes 20/20/40/80 ou valeurs propres à la branche |
| Coefficients | Coefficient effectif de la classe ; aucune table nationale codée en dur ; valeurs saisies par l'école |
| Repêchage | Colonne et total rectifié affichés uniquement si le schéma l'active |
| Pourcentage semestriel | Σ(total × coefficient) ÷ Σ(max × coefficient) × 100, affiché à une décimale |
| Pourcentage annuel | Par défaut Σ points pondérés annuels ÷ Σ maxima pondérés annuels × 100 ; règle alternative autorisée et snapshotée |
| Rang | Calculé sur le pourcentage pondéré ; ex æquo départagés par ordre alphabétique |
| Décision | Libellés et seuils configurés dans `DecisionRule` ; aucun libellé ni seuil codé en dur ; configuration obligatoire avant publication |
| Conduite / application | Échelle configurable ; valeur et libellé snapshotés |
| Signatures | Titulaire + Préfet/Directeur + sceau ; date de signature ; signature parent optionnelle |
| Vérification | QR optionnel, jeton aléatoire, page publique minimale et limitée en débit |
| Publication | Brouillon filigrané ; publié immuable ; correction par avenant |
| Versionnement | `RDC-REF-V1` immuable une fois utilisée ; spécimen officiel ultérieur → `RDC-REF-V2` |

---

## 2. Architecture de l'information

```text
Bulletin A4
├── Bandeau officiel (pays, ministère, établissement, logo)
├── Titre + année + niveau/section/option
├── Identité de l'élève et de la classe
├── Bloc Semestre 1
│   ├── Tableau adaptatif des cours
│   └── Totaux pondérés + pourcentage
├── Bloc Semestre 2
│   ├── Tableau adaptatif des cours
│   └── Totaux pondérés + pourcentage
├── Synthèse annuelle (règle configurable)
├── Absences / conduite / application
├── Signatures et sceau
└── Pied de page (édition, référence, pagination, vérification)
```

Ordre recommandé : **identité → résultats du semestre en cours → synthèse →
vie scolaire → signatures**. Le semestre en cours peut être mis en avant
(légère trame grise en digital, encadré en impression).

---

## 3. Variante A — A4 portrait, semestres empilés (recommandée)

Deux tableaux identiques se suivent : Semestre 1, puis Semestre 2. Cette variante
reste lisible à 8–9 pt, supporte un grand nombre de cours et évite les colonnes
trop étroites. Elle constitue la disposition retenue de `RDC-REF-V1` ; un spécimen
officiel ultérieur pourra justifier une nouvelle version de format.

```text
┌──────────────────────────────────────────────────────────────────────────┐
│  RÉPUBLIQUE DÉMOCRATIQUE DU CONGO                                       │
│  MINISTÈRE DE L'ENSEIGNEMENT PRIMAIRE, SECONDAIRE ET TECHNIQUE          │
│  COMPLEXE SCOLAIRE [NOM DE L'ÉTABLISSEMENT]              [LOGO/ARMOIRIES]│
│  B.P. [•] · [Adresse] · [Téléphone] · [E-mail]                          │
│                                                                          │
│                          BULLETIN DE L'ÉLÈVE                             │
│                  Année scolaire 20__–20__ · Semestre 1                   │
│         Enseignement secondaire · Section [•] · [1re] année [•]          │
├──────────────────────────────────────────────────────────────────────────┤
│ Élève : KABILA MUKENDI Grâce              Matricule : 2025-0042          │
│ Sexe : F · Né(e) le : [•]/[•]/[•] à [•] · Permis : [•]                  │
│ Classe : 1re A · Section : [•] · Option : [•] · Effectif : 42            │
│ Titulaire : [•] · Édité le : [•]/[•]/20__                                │
└──────────────────────────────────────────────────────────────────────────┘

┌────────────────────┬─────┬──────┬──────┬───────┬─────────┬──────┬──────┬─────────┬───────┐
│ COURS              │ MAX │ P1   │ P2   │ EXAM  │  TOTAL  │  %   │ COEF │   PTS   │ MAXP  │
├────────────────────┼─────┼──────┼──────┼───────┼─────────┼──────┼──────┼─────────┼───────┤
│ Français           │ 40  │ 8,0  │ 7,0  │ 13,0  │ 28/40   │ 70,0 │  4   │  112,0  │ 160,0 │
│ Mathématiques      │ 40  │ 7,0  │ 7,0  │ 11,0  │ 25/40   │ 62,5 │  4   │  100,0  │ 160,0 │
│ Anglais            │ 40  │ 9,0  │ 8,0  │ 14,0  │ 31/40   │ 77,5 │  2   │   62,0  │  80,0 │
│ Histoire           │ 40  │ 8,0  │ 8,0  │ 14,0  │ 30/40   │ 75,0 │  2   │   60,0  │  80,0 │
│ Géographie         │ 40  │ 9,0  │ 9,0  │ 14,0  │ 32/40   │ 80,0 │  2   │   64,0  │  80,0 │
│ Éducation civique  │ 40  │ 8,0  │ 7,0  │ 14,0  │ 29/40   │ 72,5 │  1   │   29,0  │  40,0 │
│ Biologie           │ 40  │ 7,0  │ 7,0  │ 13,0  │ 27/40   │ 67,5 │  2   │   54,0  │  80,0 │
│ Chimie             │ 40  │ 7,0  │ 6,0  │ 13,0  │ 26/40   │ 65,0 │  2   │   52,0  │  80,0 │
│ Physique           │ 40  │ 6,0  │ 6,0  │ 12,0  │ 24/40   │ 60,0 │  2   │   48,0  │  80,0 │
│ Informatique (O)   │ 40  │ 9,0  │ 9,0  │ 17,0  │ 35/40   │ 87,5 │  1   │   35,0  │  40,0 │
│ Musique (O)        │ 40  │ 9,0  │ 8,0  │ 16,0  │ 33/40   │ 82,5 │  1   │   33,0  │  40,0 │
├────────────────────┴─────┴──────┴──────┴───────┼─────────┼──────┼──────┼─────────┼───────┤
│                                TOTAL PONDÉRÉ  │ 649,0 / 920,0                 │ 70,5 %│
└────────────────────────────────────────────────┴─────────┴──────┴──────┴─────────┴───────┘

  (O) = cours optionnel · MAX = maximum semestriel · PTS = total × coefficient
  MAXP = maximum × coefficient · Pourcentage affiché à une décimale.
  Exemple : P1 et P2 sur 10, EXAM sur 20, TOTAL sur 40 ; ces maxima sont
  configurables par branche et constituent le schéma par défaut de `RDC-REF-V1`.

┌──────────────────────────────────────────────────────────────────────────┐
│ ABSENCES · 1er semestre : 3 justifiées · 1 non justifiée · 2 retards     │
│ CONDUITE : B (Bonne)              APPLICATION : A (Très bien)            │
├──────────────────────────────────────────────────────────────────────────┤
│ PLACE : 7e / 42        DÉCISION : [selon barème officiel]                │
│ Règle de classement : pourcentage pondéré · ex æquo par ordre alphabétique│
└──────────────────────────────────────────────────────────────────────────┘

┌───────────────────────┬───────────────────────┬──────────────────────────┐
│ Le Titulaire          │ Le Préfet / Directeur │ Sceau de l'établissement │
│                       │                       │                          │
│ [Nom, signature]      │ [Nom, signature]      │        [SCEAU]           │
│ Date : [•]            │ Date : [•]            │                          │
└───────────────────────┴───────────────────────┴──────────────────────────┘

Édité le [•] · Réf. bulletin [•] · Page 1/1 · Vérification : [QR] [URL courte]
```

### Remarques sur la variante A

- Le bloc Semestre 2 reprend exactement le même tableau (P3, P4, Examen). Si les
  deux semestres tiennent sur une page, ils sont empilés ; sinon le semestre 2
  commence page 2 avec en-tête répété.
- Le tableau du semestre 2 peut être présenté en lecture seule si la période n'est
  pas clôturée, avec des « — ».
- La ligne « TOTAL PONDÉRÉ » doit réserver une ligne pleine largeur, sans fusion
  ambiguë des cellules à l'impression.
- La place et la décision sont facultatives sur un bulletin de semestre 1 non
  annuel ; elles sont obligatoires en fin d'année. La décision utilise le libellé
  configuré dans `DecisionRule`, jamais un libellé codé en dur.
- Si le repêchage est activé, une colonne « Repêch. » et un total rectifié sont
  insérés entre l'examen et le total, ou dans la synthèse annuelle selon le
  règlement configuré. Sinon, ils sont absents.

---

## 4. Variante B — Tableau annuel à deux semestres côte à côte

Cette variante se rapproche des bulletins annuels d'une seule page, mais impose
14 à 18 colonnes. Elle est proposée pour comparaison ; elle exige une police de
7–8 pt et peut devenir illisible si les cours sont nombreux.

```text
┌──────────────┬─────┬────────────── SEMESTRE 1 ───────────┬────────────── SEMESTRE 2 ───────────┬──────────┬─────┐
│ BRANCHE      │ MAX │ P1   P2   EXAM   TOTAL   %          │ P3   P4   EXAM   TOTAL   %          │ GÉNÉRAL  │COEF │
├──────────────┼─────┼─────────────────────────────────────┼─────────────────────────────────────┼──────────┼─────┤
│ Français     │ 40  │ 8,0  7,0  13,0   28/40   70,0        │ 8,0  8,0  14,0   30/40   75,0        │  72,6 %  │  4  │
│ ...          │     │                                     │                                     │          │     │
└──────────────┴─────┴─────────────────────────────────────┴─────────────────────────────────────┴──────────┴─────┘
```

**Décision v1** : la variante A est retenue comme disposition par défaut. La
variante B reste disponible comme option de template et pourra devenir la
référence si un spécimen officiel l'impose, sans modifier les bulletins déjà
publiés.

---

## 5. Synthèse annuelle

La synthèse n'est affichée qu'en fin d'année ou selon la configuration de
l'établissement. La formule annuelle est **snapshotée dans le bulletin** ; le
format v1 retient par défaut le **pourcentage pondéré annuel**.

```text
┌──────────────────────────────────────────────────────────────────────────┐
│                        SYNTHÈSE ANNUELLE                                 │
├──────────────────────────────────────────────────────────────────────────┤
│ Semestre 1 : 70,5 %          Semestre 2 : 68,2 %                         │
│ Règle annuelle : pourcentage pondéré annuel (par défaut)                 │
│ POURCENTAGE ANNUEL : 69,4 %                                             │
│ PLACE ANNUELLE : 9e / 42     DÉCISION ANNUELLE : [libellé configuré]    │
│ Mention : [si prévue au règlement]                                      │
│ Repêchage : [absent si non activé | note, total et % rectifiés]         │
└──────────────────────────────────────────────────────────────────────────┘
```

Formule par défaut :

```text
pourcentage_annuel =
  Σ_semestres Σ_cours (total_cours × coefficient_cours)
  ─────────────────────────────────────────────────────── × 100
  Σ_semestres Σ_cours (max_cours × coefficient_cours)
```

L'école peut choisir une autre règle autorisée (par exemple la moyenne simple des
pourcentages semestriels). La règle choisie est affichée et snapshotée ; si aucune
règle n'est configurée, l'interface affiche « Synthèse annuelle non configurée »
et ne produit aucun total inventé.

---

## 6. Pagination dynamique

| Situation | Rendu |
|---|---|
| N ≤ 12 cours et 2 semestres tiennent sur une page | 1 page A4 |
| N de 13 à 20, ou en-têtes volumineux | Semestre 1 page 1, semestre 2 page 2 |
| N > 20 | Tableau continu sur plusieurs pages, en-tête et en-tête de colonnes répétés |
| Nom de cours très long | Retour à la ligne sur 2 lignes ; jamais de troncature sans infobulle |
| Ligne en fin de page | Jamais coupée : la ligne entière passe à la page suivante |
| Synthèse et signatures | Toujours sur la dernière page, après le dernier cours |

Chaque page porte : en-tête réduit de l'établissement, nom de l'élève, classe,
période, numéro de page (`Page 2/3`) et la mention « suite » sur les pages
intermédiaires. Les totaux ne sont affichés qu'à la fin du semestre concerné.

---

## 7. Déclinaison web (Next.js)

Le web n'est pas une simple photocopie du PDF : il permet de comprendre le calcul
et de naviguer entre les périodes.

```text
┌──────────────────────────────────────────────────────────────────────────┐
│ [Logo] COMPLEXE SCOLAIRE [NOM]                    [BROUILLON]  [Imprimer]│
├──────────────────────────────────────────────────────────────────────────┤
│ KABILA MUKENDI Grâce · 2025-0042 · 1re A · Effectif 42                   │
│ [Semestre 1]  [Semestre 2]  [Synthèse annuelle]                          │
├──────────────────────────────────────────────────────────────────────────┤
│  70,5 %            7e / 42            DÉCISION : [•]                    │
│  Pourcentage       Place              Conduite : B                       │
├──────────────────────────────────────────────────────────────────────────┤
│ Cours                        Max  P1   P2   Exam   Total   %   Coef     │
│ Français                      40  8,0  7,0   13,0   28/40 70,0   4      │
│ Mathématiques                 40  7,0  7,0   11,0   25/40 62,5   4      │
│ Informatique            (O)   40  9,0  9,0   17,0   35/40 87,5   1      │
│ ...                                                                      │
├──────────────────────────────────────────────────────────────────────────┤
│ Total pondéré : 649,0 / 920,0                     [Voir le calcul ⌄]    │
└──────────────────────────────────────────────────────────────────────────┘
```

### Interactions

- **Onglets** Semestre 1 / Semestre 2 / Synthèse, sans rechargement de page.
- **Badge « (O) »** sur les cours optionnels, avec infobulle « Cours optionnel
  propre à cette classe ».
- **Panneau « Voir le calcul »** : formule appliquée, coefficients effectifs,
  somme pondérée, règle de classement et arrondi. Données issues du snapshot du
  bulletin, pas recalculées à l'affichage.
- **Notes manquantes** : cellule « — » + alerte « 2 notes manquantes » visible
  pour les rôles autorisés ; les parents ne voient que le bulletin publié.
- **Statut** : brouillon (filigrane + bandeau), publié (référence, date, auteur),
  avenant (badge et lien vers le bulletin d'origine).
- **Impression** : bouton unique téléchargeant exactement le PDF officiel, pas
  une impression navigateur divergente.
- **Accessibilité** : contrastes AA, navigation clavier, en-têtes de tableau
  associés, libellés explicites, pas de couleur seule pour porter l'information.

---

## 8. Déclinaison mobile (Android / iOS)

```text
┌───────────────────────────────┐
│ ‹  Bulletin                   │
│ 1re A · Semestre 1            │
├───────────────────────────────┤
│ KABILA MUKENDI Grâce          │
│ Matricule 2025-0042           │
│ ┌───────────────────────────┐ │
│ │        70,5 %             │ │
│ │   7e / 42 · Conduite B    │ │
│ │   Décision : [•]          │ │
│ └───────────────────────────┘ │
│ [Semestre 1] [Semestre 2]     │
├───────────────────────────────┤
│ Cours (11)                ⌄   │
│ Français                70,0 %│
│ Mathématiques           62,5 %│
│ Informatique (O)        87,5 %│
│ ...                           │
├───────────────────────────────┤
│ Total pondéré 649,0 / 920,0   │
│ [Télécharger le PDF]          │
└───────────────────────────────┘
```

- Résumé en tête (pourcentage, rang, décision), liste repliable des cours.
- Les coefficients et les totaux pondérés restent accessibles en détail, mais ne
  surchargent pas l'écran initial.
- Téléchargement du PDF officiel et consultation hors ligne du dernier bulletin
  publié (cache sécurisé, effacé à la déconnexion).
- Aucune saisie de note sur cet écran ; il s'agit d'une vue de consultation.

---

## 9. Spécifications d'impression

| Élément | Proposition |
|---|---|
| Format | A4 portrait par défaut ; paysage en option pour la variante B |
| Marges | 10–12 mm, zone de reliure à gauche si registre |
| Police | Sans-serif lisible (ex. Inter/Source Sans), 8–9 pt pour le tableau, 10–12 pt pour l'en-tête |
| Couleur | Impression noir et blanc sûre ; trames grises ≤ 15 % ; couleur réservée au digital |
| Filigrane | « BROUILLON » diagonal, gris clair, uniquement avant publication |
| Signature | Espaces de signature vides, jamais d'image de signature non autorisée |
| Support | Papier cartonné sécurisé pour l'original ; mention « DUPLICATA » pour la copie |
| QR de vérification | Optionnel, en pied de page, sans donnée personnelle dans l'URL |
| Métadonnées PDF | Titre, référence, version, date, hash ; pas de données internes du tenant |

---

## 10. Vérification d'authenticité (proposition)

- QR code pointant vers un jeton aléatoire non devinable (`/v/[jeton]`), sans
  `tenant_id` ni identifiant élève dans l'URL.
- La page de vérification affiche au minimum : statut (valide / révoqué / avenant),
  établissement, année, période, classe, nom de l'élève et référence. **À arbitrer
  par le PO** : afficher le nom ou seulement un code court pour limiter l'exposition.
- Accès public limité par débit et journalisé ; aucune énumération possible.
- Un bulletin révoqué ou remplacé par un avenant indique clairement son statut.

---

## 11. Correspondance avec le modèle et le PRD

| Zone du bulletin | Source |
|---|---|
| En-tête, logo, ministère | Établissement / tenant (données institutionnelles) |
| Année, semestre, périodes | `AcademicYear`, `Period`, `ReportCard` |
| Identité élève | `Student`, `Person`, `Enrollment` |
| Classe, section, option, effectif | `Class`, `Section`, `Enrollment` |
| Lignes de cours | `ClassSubject` actives → `Subject` |
| Marqueur optionnel | `ClassSubject.is_optional` / `ReportCardLine.is_optional` |
| Coefficient affiché | `coefficient_override` sinon `SubjectOffering.coefficient` (snapshot) |
| P1, P2, examen, totaux, maxima | `SubjectResult`, `ReportCardLine` (snapshot) |
| Pourcentage et total pondéré | `ReportCard` (calcul sans arrondi intermédiaire) |
| Place et ex æquo | `RankingRule` (snapshot) |
| Décision et conduite | `DecisionRule`, `AppreciationScale` (snapshot) |
| Absences | `AttendanceRecord` agrégé sur la période |
| Signatures | Affectations titulaire/préfet + sceau de l'établissement |
| Référence et page | `ReportCard.reference`, pagination du rendu |
| Version du format | `ReportCardTemplate.format_code` (`RDC-REF-V1`), `version`, `checksum`, `snapshot_json` |
| Repêchage | `EvaluationCategory.kind = remedial`, catégories du `SubjectResult`, snapshot du bulletin |
| Règle annuelle | `ReportCardTemplate.annual_aggregation`, snapshot du bulletin |

Exigences liées : FR-ACD-016..018, FR-RCP-005/010..021, FR-NOT-007,
DRC-010/016/017/018, DM-INV-033/036..045.

---

## 12. Décisions de design v1

| # | Sujet | Décision `RDC-REF-V1` | Alternative conservée |
|---|---|---|---|
| D1 | Disposition des semestres | **A — blocs empilés** | B — tableau annuel côte à côte ; A4 paysage |
| D2 | Marqueur des cours optionnels | **Suffixe « (O) » + légende** | Pastille, italique, ligne séparée |
| D3 | Colonne coefficient | **Toujours visible** | Masquée, visible seulement dans le détail |
| D4 | Totaux pondérés | **PTS / MAXP + pourcentage** | Pourcentage seul |
| D5 | Place et ex æquo | **« 7e / 42 » + note de règle** | Place seule, sans mention |
| D6 | Décision | **Libellé issu de `DecisionRule`** | — |
| D7 | QR de vérification | **Activé par défaut, désactivable** | Pas de QR au MVP |
| D8 | Signatures | **Titulaire + Préfet/Directeur + sceau** | Signature parent optionnelle |
| D9 | Synthèse annuelle | **Page finale, pourcentage pondéré annuel par défaut** | Moyenne simple des semestres |
| D10 | Documents non publiés | **Filigrane BROUILLON, non signé** | PDF bloqué sans export |
| D11 | Notes manquantes | **« — » + anomalie** | Blocage complet de la génération |
| D12 | Couleur numérique | **Accent unique, reste neutre** | Tout monochrome |
| D13 | En-tête | **Bandeau officiel sobre** | En-tête illustré avec armoiries |

---

## 13. Versionnement et évolution du format

- `RDC-REF-V1` est immuable dès qu'un bulletin publié l'utilise.
- Le code, la version, le checksum et le schéma de mise en page sont stockés dans
  `ReportCardTemplate` ; le bulletin publié conserve `template_version` et son
  `snapshot_json`.
- Un spécimen officiel reçu ultérieurement crée `RDC-REF-V2` avec ses propres
  valeurs par défaut. Aucun bulletin antérieur n'est recalculé ni réimprimé avec
  la v2 sans avenant.
- Les règles qui restent propres à une école — coefficients, seuils, libellés de
  décision, échelle de conduite, activation du repêchage — sont **configurables et
  snapshotées**, jamais codées en dur.
- Une modification de ces règles en cours d'année ne s'applique qu'aux bulletins
  générés après la modification, et uniquement si la période n'est pas déjà
  publiée.

## 14. Ce qui déclencherait une version ultérieure

1. Réception d'un **spécimen officiel du bulletin RDC** : ordre des colonnes,
   maxima, mentions légales, signatures, codification du support.
2. Décision de l'autorité éducative sur les **libellés de décision** ou les
   **règles de repêchage**.
3. Nouvelle règle officielle de **synthèse annuelle**.
4. Évolution du **support cartonné** ou de la vérification d'authenticité.

> **Statut BMAD** : `RDC-REF-V1` est adopté comme format de référence par
> délégation du Product Owner. La Phase 3 reste ouverte jusqu'à la validation
> explicite du modèle, du design et des exigences. Aucun développement ne démarre
> avant validation et passage aux phases suivantes.
