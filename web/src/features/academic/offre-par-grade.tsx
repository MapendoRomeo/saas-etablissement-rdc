"use client";

/**
 * Offre d'un grade et d'une section (US-06-08) : une grille de toutes les
 * matières de l'école, où un coefficient saisi met la matière au programme et
 * une case vidée la retire.
 */

import * as React from "react";
import Link from "next/link";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useFiltresUrl } from "@/features/academic/filtres-url";
import {
  GrilleOffre,
  erreursLigne,
  type LigneGrille,
} from "@/features/academic/grille-offre";
import { enChamp } from "@/features/academic/schemas";
import { CONFLIT_VERSION, useRelecture } from "@/features/academic/version-perimee";
import {
  compter,
  gradesDe,
  type Grade,
  type Liste,
  type Matiere,
  type Offre,
  type Section,
  type Structure,
} from "@/features/academic/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { pageExiste } from "@/lib/navigation/plan";
import { useAnnee } from "@/lib/session";
import type { AnneeScolaire } from "@/lib/session/types";

/** Valeur du sélecteur pour l'offre commune à toutes les sections. */
const COMMUN = "commun";
/** Source « coefficients et heures proposés par les matières ». */
const PROPOSEES = "proposees";

type Saisies = Record<string, { coefficient: string; heures: string }>;

/** Saisie non enregistrée d'une offre ; tenue par l'écran, elle survit au
 * changement d'onglet. */
export type BrouillonOffre = {
  annee: string;
  grade: string;
  section: string | null;
  saisies: Saisies;
};

type Reponse = {
  items: Offre[];
  removed: number;
  deactivated: number;
  courses_added: number;
};

const nettoyer = (texte: string) =>
  texte.replace(/\s/g, "").replace(".", ",").replace(/,0*$/, "");

/** Lignes de la grille : l'offre enregistrée, recouverte par la saisie. */
function construireLignes(
  matieres: readonly Matiere[],
  offres: readonly Offre[],
  communes: readonly Offre[],
  saisies: Saisies,
): (LigneGrille & { matiereId: string })[] {
  return matieres.flatMap((matiere) => {
    const offre = offres.find((o) => o.subject.id === matiere.id);
    const commune = communes.find((o) => o.subject.id === matiere.id);
    if (!matiere.active && !offre) return [];
    const enregistre = {
      coefficient: enChamp(offre?.coefficient),
      heures: enChamp(offre?.weekly_hours),
    };
    const valeur = saisies[matiere.id] ?? enregistre;
    const change =
      nettoyer(valeur.coefficient) !== enregistre.coefficient ||
      nettoyer(valeur.heures) !== enregistre.heures;
    const presente = valeur.coefficient.trim() !== "";
    const etat = !change
      ? offre
        ? null
        : commune
          ? "Tronc commun"
          : null
      : !offre
        ? "Nouvelle"
        : presente
          ? "Modifiée"
          : "Retirée";
    return [
      {
        id: matiere.id,
        matiereId: matiere.id,
        nom: matiere.name,
        detail: matiere.active ? matiere.code : `${matiere.code} · désactivée`,
        coefficient: valeur.coefficient,
        heures: valeur.heures,
        // Rappelle ce qui s'applique, ou ce que la matière propose.
        inviteCoefficient: commune ? enChamp(commune.coefficient) : undefined,
        inviteHeures: commune ? enChamp(commune.weekly_hours) : undefined,
        etat,
        change,
      },
    ];
  });
}

/** Offre enregistrée d'un autre grade ou d'une autre section. */
type Source = { cle: string; libelle: string; offres: Offre[] };

function sourcesDe(
  offres: readonly Offre[],
  grades: readonly Grade[],
  sections: readonly Section[],
): Source[] {
  const sources = new Map<string, Source>();
  for (const offre of offres) {
    const cle = `${offre.grade_id}/${offre.section_id ?? COMMUN}`;
    const connue = sources.get(cle);
    if (connue) {
      connue.offres.push(offre);
      continue;
    }
    const grade = grades.find(({ id }) => id === offre.grade_id);
    if (!grade) continue;
    const section = sections.find(({ id }) => id === offre.section_id);
    sources.set(cle, {
      cle,
      libelle: section
        ? `${grade.name}, ${section.name}`
        : grade.section_ids.length > 0
          ? `${grade.name}, tronc commun`
          : grade.name,
      offres: [offre],
    });
  }
  return [...sources.values()];
}

function GrilleGrade({
  annee,
  grade,
  section,
  matieres,
  offres,
  sources,
  modifiable,
  saisies,
  surSaisies,
  surModification,
}: {
  annee: AnneeScolaire;
  grade: Grade;
  section: string | null;
  matieres: readonly Matiere[];
  /** Toutes les offres actives de l'année. */
  offres: readonly Offre[];
  /** Offres dont on peut partir. */
  sources: readonly Source[];
  modifiable: boolean;
  saisies: Saisies;
  /** Reçoit une fonction : un collage modifie plusieurs lignes d'un coup. */
  surSaisies: (modifier: (avant: Saisies) => Saisies) => void;
  /** Prévient l'écran qu'une saisie n'est pas enregistrée. */
  surModification: (modifie: boolean) => void;
}) {
  const [appliquer, setAppliquer] = React.useState(true);
  const duGrade = offres.filter((offre) => offre.grade_id === grade.id);
  const enregistrees = duGrade.filter((offre) => offre.section_id === section);
  const communes = section
    ? duGrade.filter((offre) => offre.section_id === null)
    : [];
  const lignes = construireLignes(matieres, enregistrees, communes, saisies);
  const changements = lignes.filter((ligne) => ligne.change).length;
  const erreurs = lignes.some((ligne) => erreursLigne(ligne).length > 0);
  const auProgramme = lignes.filter(
    (ligne) => ligne.coefficient.trim() !== "" || ligne.inviteCoefficient,
  ).length;
  const [refuse, setRefuse] = React.useState(false);

  React.useEffect(() => {
    surModification(changements > 0);
  }, [surModification, changements]);
  useAvertissementSortie(changements > 0);

  const enregistrer = useEcriture<void, Reponse>({
    methode: "PUT",
    chemin: "/academics/offerings",
    corps: () => ({
      academic_year_id: annee.id,
      grade_id: grade.id,
      section_id: section,
      items: lignes
        .filter((ligne) => ligne.coefficient.trim() !== "")
        .map((ligne) => ({
          subject_id: ligne.matiereId,
          coefficient: nettoyer(ligne.coefficient).replace(",", "."),
          weekly_hours: nettoyer(ligne.heures).replace(",", ".") || null,
        })),
      versions: Object.fromEntries(
        enregistrees.map((offre) => [offre.id, offre.version]),
      ),
      apply_to_classes: appliquer && grade.class_count > 0,
    }),
    invalide: ["/academics"],
    succes: ({ courses_added, deactivated }) =>
      [
        "Offre enregistrée.",
        courses_added > 0 ? `${courses_added} cours ajoutés aux classes.` : "",
        deactivated > 0
          ? "Les classes existantes gardent les cours retirés de l'offre."
          : "",
      ]
        .filter(Boolean)
        .join(" "),
  });
  const relireSiPerimee = useRelecture();
  const perimee = enregistrer.error?.code === CONFLIT_VERSION;
  const autres = sources.filter(
    ({ cle }) => cle !== `${grade.id}/${section ?? COMMUN}`,
  );

  /** Remplit la grille ; rien n'est enregistré tant que l'on ne valide pas. */
  function copier(cle: string) {
    const source = autres.find((autre) => autre.cle === cle);
    const valeursDe = (matiereId: string) => {
      const matiere = matieres.find(({ id }) => id === matiereId);
      if (cle === PROPOSEES) {
        return matiere?.active
          ? [matiere.default_coefficient, matiere.weekly_hours]
          : [];
      }
      const offre = source?.offres.find((o) => o.subject.id === matiereId);
      return [offre?.coefficient, offre?.weekly_hours];
    };
    surSaisies(() =>
      Object.fromEntries(
        lignes.map(({ matiereId }) => {
          const [coefficient, heures] = valeursDe(matiereId);
          return [
            matiereId,
            { coefficient: enChamp(coefficient), heures: enChamp(heures) },
          ];
        }),
      ),
    );
  }

  /** Une matière qui entre au programme reprend ses heures habituelles. */
  function saisir(id: string, valeur: { coefficient: string; heures: string }) {
    const avant = lignes.find((ligne) => ligne.matiereId === id);
    const entre =
      avant?.coefficient.trim() === "" &&
      valeur.coefficient.trim() !== "" &&
      valeur.heures.trim() === "";
    const heures = entre
      ? enChamp(matieres.find((matiere) => matiere.id === id)?.weekly_hours)
      : valeur.heures;
    surSaisies((actuelles) => ({ ...actuelles, [id]: { ...valeur, heures } }));
  }

  return (
    <div className="flex flex-col gap-4">
      {modifiable ? (
        <Select value="" onValueChange={copier}>
          <SelectTrigger
            aria-label="Remplir la grille depuis"
            className="w-full md:w-70"
          >
            <SelectValue placeholder="Remplir la grille depuis…" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={PROPOSEES}>
              Valeurs proposées par les matières
            </SelectItem>
            {autres.map(({ cle, libelle }) => (
              <SelectItem key={cle} value={cle}>
                {libelle}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      ) : null}
      {perimee ? (
        <Alerte
          ton="attention"
          titre="Cette offre a été modifiée entre-temps par quelqu'un d'autre."
        >
          Ses nouvelles valeurs sont affichées et votre saisie est conservée :
          vérifiez-la, puis enregistrez de nouveau.
        </Alerte>
      ) : enregistrer.error ? (
        <AlerteErreur
          titre={enregistrer.error.message}
          details={enregistrer.error.details}
          requestId={enregistrer.error.requestId}
        />
      ) : null}
      <GrilleOffre
        legende={`Offre de ${grade.name}`}
        lignes={lignes}
        lectureSeule={!modifiable}
        surSaisie={saisir}
      />
      {modifiable ? (
        <BarreActions
          resume={
            refuse && erreurs
              ? "Corrigez les lignes signalées avant d'enregistrer."
              : [
                  `${compter(auProgramme, "matière")} au programme`,
                  changements > 0
                    ? compter(
                        changements,
                        "modification non enregistrée",
                        "modifications non enregistrées",
                      )
                    : null,
                ]
                  .filter(Boolean)
                  .join(" · ")
          }
        >
          {grade.class_count > 0 ? (
            <label className="flex min-h-11 items-center gap-2.5 pr-2 text-small md:min-h-9">
              <Checkbox
                checked={appliquer}
                onCheckedChange={(coche) => setAppliquer(coche === true)}
              />
              Ajouter les nouveaux cours aux classes existantes
            </label>
          ) : null}
          {changements > 0 ? (
            <Button
              variant="secondary"
              disabled={enregistrer.isPending}
              onClick={() => {
                surSaisies(() => ({}));
                setRefuse(false);
                enregistrer.reset();
              }}
            >
              Annuler
            </Button>
          ) : null}
          <Button
            loading={enregistrer.isPending}
            disabled={changements === 0}
            onClick={() => {
              setRefuse(erreurs);
              if (erreurs) return;
              // La saisie s'efface une fois l'offre relue, sans clignoter.
              enregistrer.mutate(undefined, {
                onSuccess: () => surSaisies(() => ({})),
                onError: relireSiPerimee,
              });
            }}
          >
            Enregistrer l&apos;offre
          </Button>
        </BarreActions>
      ) : null}
    </div>
  );
}

function RepriseAnnee({ annee }: { annee: AnneeScolaire }) {
  const { annees } = useAnnee();
  // Les années sont rendues de la plus récente à la plus ancienne.
  const precedente = annees[annees.findIndex((a) => a.id === annee.id) + 1];
  const reprendre = useEcriture<{ id: string }, { copied: number }>({
    chemin: "/academics/offerings/copy",
    corps: ({ id }) => ({ from_year_id: id, academic_year_id: annee.id }),
    invalide: ["/academics"],
    succes: ({ copied }) =>
      copied === 0
        ? "L'année précédente n'a pas d'offre à reprendre."
        : `${compter(copied, "offre reprise", "offres reprises")}.`,
  });
  if (!precedente) return null;
  return (
    <Alerte
      titre={`Aucune offre en ${annee.name}.`}
      action={
        <Button
          variant="secondary"
          loading={reprendre.isPending}
          loadingText="Reprise…"
          onClick={() => reprendre.mutate({ id: precedente.id })}
        >
          Reprendre l&apos;offre de {precedente.name}
        </Button>
      }
    >
      {reprendre.error?.message ??
        "Partez des matières et coefficients de l'année précédente, puis ajustez-les."}
    </Alerte>
  );
}

export function OffreParGrade({
  modifiable,
  brouillon,
  surBrouillon,
}: {
  modifiable: boolean;
  brouillon: BrouillonOffre | null;
  surBrouillon: React.Dispatch<React.SetStateAction<BrouillonOffre | null>>;
}) {
  const { annee, lectureSeule } = useAnnee();
  const { lire, modifier } = useFiltresUrl();
  const structure = useLecture<Structure>("/academics/structure");
  const matieres = useLecture<Liste<Matiere>>("/academics/subjects", {
    parametres: { include_inactive: true },
  });
  const offres = useLecture<Liste<Offre>>(
    annee ? "/academics/offerings" : null,
    { parametres: { year_id: annee?.id } },
  );
  const [modifie, setModifie] = React.useState(false);
  const [demande, setDemande] = React.useState<Record<
    string,
    string | null
  > | null>(null);

  if (!annee) {
    return (
      <EmptyState
        title="Aucune année scolaire n'est active."
        description="L'offre de matières se définit pour une année."
      />
    );
  }

  /** Change de grade ou de section, après confirmation si une saisie attend. */
  const aller = (changements: Record<string, string | null>) =>
    modifie ? setDemande(changements) : modifier(changements);
  // De retour sur l'onglet, l'écran rouvre l'offre en cours de saisie.
  const enCours =
    lire("grade") === "" && brouillon?.annee === annee.id ? brouillon : null;

  return (
    <EtatLecture
      lecture={structure}
      titreErreur="Les grades n'ont pas pu être chargés."
    >
      {(donnees) => {
        const grades = gradesDe(donnees).filter((grade) => grade.ouvert);
        const grade =
          grades.find((g) => g.id === (enCours?.grade ?? lire("grade"))) ??
          grades[0];
        if (!grade) {
          return (
            <EmptyState
              title="Aucun grade n'est défini."
              description="L'offre se fixe grade par grade."
              action={
                pageExiste("/configuration/structure") ? (
                  <Button variant="secondary" asChild>
                    <Link href="/configuration/structure">
                      Définir la structure
                    </Link>
                  </Button>
                ) : undefined
              }
            />
          );
        }
        const sections = donnees.sections.filter((section) =>
          grade.section_ids.includes(section.id),
        );
        const section =
          sections.find(
            (s) => s.id === (enCours ? enCours.section : lire("section")),
          )?.id ?? null;
        const cible = { annee: annee.id, grade: grade.id, section };
        const saisiesDe = (actuel: BrouillonOffre | null) =>
          actuel?.annee === cible.annee &&
          actuel.grade === cible.grade &&
          actuel.section === cible.section
            ? actuel.saisies
            : {};
        return (
          <div className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center gap-2">
              <Select
                value={grade.id}
                onValueChange={(id) => aller({ grade: id, section: null })}
              >
                <SelectTrigger aria-label="Grade" className="w-full md:w-70">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {donnees.levels.map((niveau) => {
                    const duNiveau = grades.filter(
                      (g) => g.niveau === niveau.code,
                    );
                    return duNiveau.length > 0 ? (
                      <SelectGroup key={niveau.id}>
                        <SelectLabel>{niveau.name}</SelectLabel>
                        {duNiveau.map((g) => (
                          <SelectItem key={g.id} value={g.id}>
                            {g.name}
                          </SelectItem>
                        ))}
                      </SelectGroup>
                    ) : null;
                  })}
                </SelectContent>
              </Select>
              {sections.length > 0 ? (
                <Select
                  value={section ?? COMMUN}
                  onValueChange={(id) =>
                    aller({
                      grade: grade.id,
                      section: id === COMMUN ? null : id,
                    })
                  }
                >
                  <SelectTrigger
                    aria-label="Section"
                    className="w-full md:w-70"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value={COMMUN}>
                      Tronc commun à toutes les sections
                    </SelectItem>
                    {sections.map((s) => (
                      <SelectItem key={s.id} value={s.id}>
                        {s.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : null}
            </div>
            <p className="max-w-texte text-small text-texte-2">
              Saisissez un coefficient pour mettre la matière au programme ;
              videz-le pour la retirer.
              {section
                ? " En gris, la valeur du tronc commun : elle s'applique tant que la section n'a pas la sienne."
                : ""}
            </p>
            <EtatLecture
              lecture={matieres}
              titreErreur="Les matières n'ont pas pu être chargées."
              estVide={({ items }) => items.length === 0}
              vide={
                <EmptyState
                  title="Aucune matière n'est encore définie."
                  description="Ajoutez les matières de l'école avant de fixer l'offre."
                />
              }
            >
              {({ items }) => (
                <EtatLecture
                  lecture={offres}
                  titreErreur="L'offre n'a pas pu être chargée."
                >
                  {(offresAnnee) => (
                    <>
                      {offresAnnee.items.length === 0 &&
                      modifiable &&
                      !lectureSeule ? (
                        <RepriseAnnee annee={annee} />
                      ) : null}
                      <GrilleGrade
                        key={Object.values(cible).join("/")}
                        annee={annee}
                        grade={grade}
                        section={section}
                        matieres={items}
                        offres={offresAnnee.items}
                        sources={sourcesDe(
                          offresAnnee.items,
                          grades,
                          donnees.sections,
                        )}
                        modifiable={modifiable && !lectureSeule}
                        saisies={saisiesDe(brouillon)}
                        surSaisies={(changer) =>
                          surBrouillon((actuel) => ({
                            ...cible,
                            saisies: changer(saisiesDe(actuel)),
                          }))
                        }
                        surModification={setModifie}
                      />
                    </>
                  )}
                </EtatLecture>
              )}
            </EtatLecture>
            <ConfirmDialog
              open={demande !== null}
              onOpenChange={(ouvert) => {
                if (!ouvert) setDemande(null);
              }}
              title="Quitter cette offre sans l'enregistrer ?"
              description={<p>Les coefficients modifiés seront perdus.</p>}
              cancelLabel="Continuer la saisie"
              confirmLabel="Quitter sans enregistrer"
              variant="destructive"
              onConfirm={() => {
                surBrouillon(null);
                if (demande) modifier(demande);
                setDemande(null);
              }}
            />
          </div>
        );
      }}
    </EtatLecture>
  );
}
