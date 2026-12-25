"use client";

/**
 * Cours d'une classe (UC-ACD-007) : cours obligatoires de l'offre et cours
 * optionnels propres à la classe, avec leur coefficient effectif.
 */

import * as React from "react";
import Link from "next/link";
import { CircleOff, Pencil, Plus, RotateCcw } from "lucide-react";
import { toast } from "sonner";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampInterrupteur,
  ChampRecherche,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { AlerteErreur } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { NomMatiere } from "@/features/academic/couleurs";
import {
  coefficientOptionnel,
  enChamp,
  heuresOptionnelles,
} from "@/features/academic/schemas";
import {
  type Classe,
  type Cours,
  type Liste,
  type Matiere,
} from "@/features/academic/types";
import {
  VersionPerimee,
  useRelecture,
} from "@/features/academic/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDecimal } from "@/lib/format";
import { pageExiste } from "@/lib/navigation/plan";
import { usePermissions } from "@/lib/session";

const RELIRE = ["/academics"];

const schemaAjout = z.object({
  subject_id: choixRequis("Choisissez une matière."),
  is_optional: z.boolean(),
  coefficient: coefficientOptionnel(),
  weekly_hours: heuresOptionnelles(),
});

function FormulaireAjout({
  classe,
  suivis,
  surFin,
}: {
  classe: Classe;
  /** Matières déjà suivies par la classe. */
  suivis: ReadonlySet<string>;
  surFin: () => void;
}) {
  const matieres = useLecture<Liste<Matiere>>("/academics/subjects");
  const [choisie, setChoisie] = React.useState<Matiere | null>(null);
  const formulaire = useFormulaire({
    schema: schemaAjout,
    valeurs: {
      subject_id: "",
      is_optional: true,
      coefficient: "",
      weekly_hours: "",
    },
  });
  const ajouter = useEcriture<z.output<typeof schemaAjout>, Cours>({
    chemin: `/academics/classes/${classe.id}/subjects`,
    invalide: RELIRE,
    succes: (cours) => `${cours.subject.name} ajouté à ${classe.display_name}.`,
    apresSucces: surFin,
  });
  return (
    <EtatLecture
      lecture={matieres}
      titreErreur="Les matières n'ont pas pu être chargées."
    >
      {({ items }) => (
        <Formulaire formulaire={formulaire} surEnvoi={ajouter.mutateAsync}>
          <ChampRecherche<Matiere>
            nom="subject_id"
            libelle="Matière"
            invite="Rechercher une matière"
            aucun="Aucune autre matière active."
            options={items.filter((matiere) => !suivis.has(matiere.id))}
            cleDe={(matiere) => matiere.id}
            libelleDe={(matiere) => matiere.name}
            detailDe={(matiere) => matiere.code}
            surChoix={setChoisie}
          />
          <ChampInterrupteur
            nom="is_optional"
            libelle="Cours optionnel"
            aide="Propre à cette classe. Un cours obligatoire doit figurer dans l'offre du grade."
          />
          <RangeeChamps>
            <ChampTexte
              nom="coefficient"
              libelle="Coefficient"
              inputMode="decimal"
              facultatif
              aide={
                choisie
                  ? `Vide : celui de l'offre, sinon ${formatDecimal(choisie.default_coefficient)}.`
                  : "Vide : celui de l'offre."
              }
            />
            <ChampTexte
              nom="weekly_hours"
              libelle="Heures par semaine"
              inputMode="decimal"
              facultatif
            />
          </RangeeChamps>
          <ActionsFormulaire
            libelle="Ajouter le cours"
            libelleEnCours="Ajout…"
            surAnnulation={surFin}
          />
        </Formulaire>
      )}
    </EtatLecture>
  );
}

const schemaCours = z.object({
  coefficient_override: coefficientOptionnel(),
  weekly_hours_override: heuresOptionnelles(),
  is_optional: z.boolean(),
});

function FormulaireCours({
  cours,
  surFin,
}: {
  cours: Cours;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaCours,
    valeurs: {
      coefficient_override: enChamp(cours.coefficient_override),
      weekly_hours_override: enChamp(cours.weekly_hours_override),
      is_optional: cours.is_optional,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaCours>, Cours>({
    methode: "PUT",
    chemin: `/academics/class-subjects/${cours.id}`,
    corps: (saisie) => ({ ...saisie, version: cours.version }),
    invalide: RELIRE,
    succes: "Cours enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} />
      <RangeeChamps>
        <ChampTexte
          nom="coefficient_override"
          libelle="Coefficient de la classe"
          inputMode="decimal"
          facultatif
          aide={`Vide : ${formatDecimal(cours.offering_coefficient)}, celui de l'offre.`}
        />
        <ChampTexte
          nom="weekly_hours_override"
          libelle="Heures par semaine"
          inputMode="decimal"
          facultatif
          aide="Vide : celles de l'offre."
        />
      </RangeeChamps>
      <ChampInterrupteur nom="is_optional" libelle="Cours optionnel" />
      <ActionsFormulaire
        libelle="Enregistrer le cours"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function somme(cours: readonly Cours[], champ: "coefficient" | "weekly_hours") {
  return formatDecimal(
    cours.reduce((total, c) => total + Number(c[champ] ?? 0), 0),
  );
}

function colonnes(avecRetires: boolean): readonly Colonne<Cours>[] {
  return [
    {
      cle: "subject",
      titre: "Cours",
      rendu: (c) => (
        <NomMatiere nom={c.subject.name} eteinte={!c.active}>
          <span className={c.active ? "font-semibold" : "text-texte-2"}>
            {c.subject.name}
            {c.is_optional ? (
              <span className="font-normal text-texte-2"> · optionnel</span>
            ) : null}
          </span>
        </NomMatiere>
      ),
    },
    {
      cle: "teacher",
      titre: "Enseignant",
      rendu: (c) => (
        <span className="max-md:pl-12">
          {avecRetires && !c.active ? (
            <span className="text-texte-3">Retiré de la classe</span>
          ) : (
            (c.teacher?.display_name ?? (
              <span className="font-medium text-alerte">À affecter</span>
            ))
          )}
        </span>
      ),
    },
    {
      cle: "weekly_hours",
      titre: "Heures",
      alignement: "droite",
      mobile: "masquee",
      rendu: (c) =>
        c.weekly_hours ? (
          `${formatDecimal(c.weekly_hours)} h`
        ) : (
          <span className="text-texte-3">—</span>
        ),
    },
    {
      cle: "coefficient",
      titre: "Coefficient",
      alignement: "droite",
      mobile: "valeur",
      rendu: (c) => (
        <span
          title={
            c.coefficient_override
              ? `Propre à la classe ; offre : ${formatDecimal(c.offering_coefficient)}`
              : undefined
          }
        >
          {formatDecimal(c.coefficient)}
          {c.coefficient_override ? (
            <span className="text-texte-2">
              *<span className="sr-only"> propre à la classe</span>
            </span>
          ) : null}
        </span>
      ),
    },
  ];
}

/** Cours de la classe, retirés compris : lus une fois pour toute la fiche. */
export function useCoursClasse(classe: string) {
  return useLecture<Liste<Cours>>(`/academics/classes/${classe}/subjects`, {
    parametres: { include_inactive: true },
  });
}

export function CoursClasse({
  classe,
  modifiable,
}: {
  classe: Classe;
  modifiable: boolean;
}) {
  const { peut } = usePermissions();
  const [retires, setRetires] = React.useState(false);
  const [ajout, setAjout] = React.useState(false);
  // Seul l'identifiant est retenu : le cours se relit dans la liste courante.
  const [editionId, setEdition] = React.useState<string | null>(null);
  const [retraitId, setRetrait] = React.useState<string | null>(null);
  const relireSiPerimee = useRelecture();
  const chemin = `/academics/classes/${classe.id}/subjects`;
  const lecture = useCoursClasse(classe.id);
  const appliquer = useEcriture<void, { added: number }>({
    chemin: `${chemin}/apply-offering`,
    invalide: RELIRE,
    apresSucces: ({ added }) => {
      if (added > 0) {
        toast.success(
          `${added} cours ${added > 1 ? "ajoutés" : "ajouté"} depuis l'offre du grade.`,
        );
      }
    },
  });
  const retirer = useEcriture<Cours, Cours>({
    chemin: (cours) => `/academics/class-subjects/${cours.id}/deactivate`,
    corps: (cours) => ({ version: cours.version }),
    invalide: RELIRE,
    succes: (cours) => `${cours.subject.name} retiré de la classe.`,
    apresSucces: () => setRetrait(null),
  });
  const reprendre = useEcriture<Cours, Cours>({
    methode: "PUT",
    chemin: (cours) => `/academics/class-subjects/${cours.id}`,
    corps: (cours) => ({
      coefficient_override: cours.coefficient_override,
      weekly_hours_override: cours.weekly_hours_override,
      active: true,
      version: cours.version,
    }),
    invalide: RELIRE,
    succes: (cours) => `${cours.subject.name} de nouveau suivi par la classe.`,
  });

  const tous = lecture.data?.items ?? [];
  const edition = tous.find(({ id }) => id === editionId) ?? null;
  const retrait = tous.find(({ id }) => id === retraitId) ?? null;
  const actifs = tous.filter((cours) => cours.active);
  const nombreRetires = tous.length - actifs.length;
  const affiches = retires ? tous : actifs;
  const surcharge = actifs.some((cours) => cours.coefficient_override);
  const affectations = pageExiste("/personnel/affectations");
  // Des cours retirés prouvent que le grade a bien une offre.
  const offreVide = appliquer.data?.added === 0 && tous.length === 0;
  const erreur = appliquer.error ?? reprendre.error;

  return (
    <SectionPage
      titre="Cours"
      aide={
        surcharge
          ? "* Coefficient propre à la classe ; les autres suivent l'offre du grade."
          : undefined
      }
      actions={
        <>
          {nombreRetires > 0 ? (
            <Button variant="ghost" onClick={() => setRetires(!retires)}>
              {retires
                ? "Masquer les cours retirés"
                : `Voir les cours retirés (${nombreRetires})`}
            </Button>
          ) : null}
          {affectations && peut("assignment.manage") && actifs.length > 0 ? (
            <Button variant="ghost" asChild>
              <Link href={`/personnel/affectations?classe=${classe.id}`}>
                Affecter les enseignants
              </Link>
            </Button>
          ) : null}
          {modifiable && actifs.length > 0 ? (
            <Button variant="secondary" onClick={() => setAjout(true)}>
              <Plus aria-hidden="true" className="size-4" />
              Ajouter un cours
            </Button>
          ) : null}
        </>
      }
    >
      {erreur ? (
        <AlerteErreur
          titre={erreur.message}
          details={erreur.details}
          requestId={erreur.requestId}
        />
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les cours n'ont pas pu être chargés."
      >
        {() =>
          affiches.length === 0 ? (
            <EmptyState
              title={
                offreVide
                  ? `Aucune matière n'est au programme de ${classe.grade.name}.`
                  : "Cette classe n'a pas encore de cours."
              }
              description={
                offreVide
                  ? "Définissez l'offre du grade, ou ajoutez un cours propre à cette classe."
                  : "Les cours obligatoires viennent de l'offre du grade ; un cours optionnel s'ajoute à la classe."
              }
              action={
                modifiable ? (
                  <div className="flex flex-wrap justify-center gap-2">
                    {offreVide && peut("academic.subject.manage") ? (
                      <Button variant="secondary" asChild>
                        <Link
                          href={`/configuration/matieres?onglet=offres&grade=${classe.grade.id}`}
                        >
                          Définir l&apos;offre du grade
                        </Link>
                      </Button>
                    ) : (
                      <Button
                        variant="secondary"
                        loading={appliquer.isPending}
                        loadingText="Reprise…"
                        onClick={() => appliquer.mutate()}
                      >
                        Reprendre l&apos;offre du grade
                      </Button>
                    )}
                    <Button variant="ghost" onClick={() => setAjout(true)}>
                      Ajouter un cours
                    </Button>
                  </div>
                ) : undefined
              }
            />
          ) : (
            <Tableau
              legende={`Cours de ${classe.display_name}`}
              colonnes={colonnes(retires)}
              lignes={affiches}
              cle={(cours) => cours.id}
              total={{
                libelle: `Total : ${actifs.length} cours`,
                cellules: {
                  weekly_hours: `${somme(actifs, "weekly_hours")} h`,
                  coefficient: somme(actifs, "coefficient"),
                },
              }}
              actions={
                modifiable
                  ? (cours) => (
                      <MenuActions
                        libelle={`Actions pour ${cours.subject.name}`}
                        actions={
                          cours.active
                            ? [
                                {
                                  libelle: "Modifier",
                                  icone: Pencil,
                                  surChoix: () => setEdition(cours.id),
                                },
                                {
                                  libelle: "Retirer de la classe",
                                  icone: CircleOff,
                                  destructive: true,
                                  surChoix: () => {
                                    retirer.reset();
                                    setRetrait(cours.id);
                                  },
                                },
                              ]
                            : [
                                {
                                  libelle: "Reprendre ce cours",
                                  icone: RotateCcw,
                                  surChoix: () =>
                                    reprendre.mutate(cours, {
                                      onError: relireSiPerimee,
                                    }),
                                },
                              ]
                        }
                      />
                    )
                  : undefined
              }
            />
          )
        }
      </EtatLecture>

      <Sheet open={ajout} onOpenChange={setAjout}>
        <SheetContent
          titre="Ajouter un cours"
          description={classe.display_name}
        >
          <FormulaireAjout
            classe={classe}
            suivis={new Set(actifs.map((cours) => cours.subject.id))}
            surFin={() => setAjout(false)}
          />
        </SheetContent>
      </Sheet>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setEdition(null);
        }}
      >
        {edition ? (
          <SheetContent
            titre={edition.subject.name}
            description={classe.display_name}
          >
            <FormulaireCours
              key={edition.version}
              cours={edition}
              surFin={() => setEdition(null)}
            />
          </SheetContent>
        ) : null}
      </Sheet>
      <ConfirmDialog
        open={retrait !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setRetrait(null);
        }}
        title={`Retirer ${retrait?.subject.name ?? "ce cours"} de la classe ?`}
        description={
          <p>
            Le cours quitte les prochains bulletins, l&apos;appel et la saisie
            des notes de {classe.display_name}. Son enseignant et ses
            évaluations restent dans l&apos;historique ; vous pourrez le
            reprendre.
          </p>
        }
        confirmLabel="Retirer le cours"
        loadingLabel="Retrait…"
        variant="destructive"
        loading={retirer.isPending}
        error={retirer.error?.message}
        onConfirm={() => {
          if (retrait) retirer.mutate(retrait, { onError: relireSiPerimee });
        }}
      />
    </SectionPage>
  );
}
