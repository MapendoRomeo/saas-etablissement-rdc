"use client";

/**
 * Réinscription d'une classe dans une nouvelle année, ou changement de classe
 * de plusieurs élèves. L'API applique tout ou rien.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  dateRequise,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { BarreActions } from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  LECTURES_ELEVES,
  optionsClasses,
  useClasses,
} from "@/features/eleves/donnees";
import { pluriel } from "@/features/eleves/libelles";
import type { ClassRef, LigneInscription } from "@/features/eleves/types";
import {
  ErreurApi,
  useEcriture,
  useLecture,
  type PageApi,
} from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";
import {
  PARAMETRE_ANNEE,
  useAnnee,
  usePermissions,
  type AnneeScolaire,
} from "@/lib/session";

export type OperationLot = "reinscription" | "changement";

const PAR_LOT = 100;

const TEXTES = {
  reinscription: {
    titre: "Réinscrire en lot",
    aide: "Choisissez la classe d'origine, puis celle où les élèves entrent.",
    source: "Classe d'origine",
    cible: "Nouvelle classe",
    date: "Date d'inscription",
    vide: "Tous les élèves de cette classe sont déjà inscrits dans l'année choisie.",
  },
  changement: {
    titre: "Changer de classe en lot",
    aide: "Les notes et présences déjà saisies restent dans le dossier de chaque élève.",
    source: "Classe actuelle",
    cible: "Nouvelle classe",
    date: "Date d'effet",
    vide: "Aucun élève n'est inscrit dans cette classe.",
  },
} as const;

function schemaLot(changement: boolean) {
  return z
    .object({
      source_year: choixRequis("Choisissez l'année d'origine."),
      source_class: choixRequis("Choisissez la classe d'origine."),
      target_year: choixRequis("Choisissez l'année d'accueil."),
      class_id: choixRequis("Choisissez la nouvelle classe."),
      date: dateRequise().refine(
        (date) => date <= aujourdhui(),
        "La date ne peut pas être dans le futur.",
      ),
      reason: z.string().trim().max(500, "500 caractères au maximum."),
    })
    .superRefine((saisie, contexte) => {
      if (changement && !saisie.reason) {
        contexte.addIssue({
          code: "custom",
          path: ["reason"],
          message: "Indiquez le motif du changement.",
        });
      }
    });
}

/**
 * Années proposées d'office : de l'année en cours vers la suivante si elle est
 * préparée, sinon de la précédente vers celle en cours.
 */
function anneesProposees(
  annee: AnneeScolaire | null,
  annees: readonly AnneeScolaire[],
) {
  const suivante = annees.find(({ status }) => status === "planned");
  const precedente = annees.find(({ status }) => status === "closed");
  return suivante
    ? { source: annee, cible: suivante }
    : { source: precedente ?? annee, cible: annee };
}

export function OperationEnLot({ operation }: { operation: OperationLot }) {
  const { peut } = usePermissions();
  const { annee, annees } = useAnnee();
  const permise = peut(
    operation === "changement" ? "enrollment.transfer" : "enrollment.create",
  );
  if (!permise) return <AccesRefuse />;
  const { source, cible } =
    operation === "changement"
      ? { source: annee, cible: annee }
      : anneesProposees(annee, annees);
  return (
    <FormulaireLot
      // La liste des années peut arriver après le premier affichage.
      key={`${source?.id}-${cible?.id}`}
      operation={operation}
      annees={annees}
      source={source?.id ?? ""}
      cible={cible?.id ?? ""}
    />
  );
}

function FormulaireLot({
  operation,
  annees,
  source,
  cible: accueil,
}: {
  operation: OperationLot;
  annees: readonly AnneeScolaire[];
  source: string;
  cible: string;
}) {
  const changement = operation === "changement";
  const textes = TEXTES[operation];
  const router = useRouter();
  const { peut } = usePermissions();
  const schema = React.useMemo(() => schemaLot(changement), [changement]);
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      source_year: source,
      source_class: "",
      target_year: accueil,
      class_id: "",
      date: aujourdhui(),
      reason: "",
    },
  });
  const [source_year, source_class, target_year, class_id] = formulaire.watch([
    "source_year",
    "source_class",
    "target_year",
    "class_id",
  ]);
  const anneeCible = changement ? source_year : target_year;
  const { classes: classesSource } = useClasses(source_year || null);
  const { classes: classesCible, lecture: lectureCible } = useClasses(
    anneeCible || null,
  );
  /** Année d'accueil préparée sans ses classes : rien à choisir. */
  const sansClasse =
    !changement && lectureCible.isSuccess && classesCible.length === 0;
  const eleves = useLecture<PageApi<LigneInscription>>(
    source_class ? "/enrollments" : null,
    {
      parametres: {
        class_id: source_class,
        status: changement ? "active" : undefined,
        not_enrolled_in: changement ? undefined : anneeCible,
        page_size: PAR_LOT,
      },
      fraicheur: 0,
    },
  );
  /** Exclus plutôt que retenus : tous les élèves sont cochés au départ. */
  const [exclus, setExclus] = React.useState<ReadonlySet<string>>(new Set());
  const [pleine, setPleine] = React.useState<string | null>(null);
  const depasser = React.useRef(false);
  const refFormulaire = React.useRef<HTMLFormElement>(null);

  // Les élèves partis ne se réinscrivent pas en lot ; un élève sorti puis
  // revenu a deux inscriptions dans la même classe.
  const lignes = React.useMemo(() => {
    const vues = new Set<string>();
    return (eleves.data?.items ?? []).filter(({ status, student }) => {
      if (status !== "active" && status !== "completed") return false;
      if (vues.has(student.id)) return false;
      vues.add(student.id);
      return true;
    });
  }, [eleves.data]);
  const retenues = lignes.filter((ligne) => !exclus.has(ligne.id));
  const tronquee = (eleves.data?.total ?? 0) > PAR_LOT;

  const envoyer = useEcriture<
    Record<string, unknown>,
    { count: number; class: ClassRef }
  >({
    chemin: changement ? "/enrollments/batch/change-class" : "/enrollments/batch",
    invalide: LECTURES_ELEVES,
    succes: ({ count, class: classe }) =>
      changement
        ? `${pluriel(count, "élève est passé", "élèves sont passés")} en ${classe.display_name}.`
        : `${pluriel(count, "élève est inscrit", "élèves sont inscrits")} en ${classe.display_name}.`,
    apresSucces: () => router.push("/eleves/inscriptions"),
  });

  async function soumettre(saisie: z.output<typeof schema>) {
    if (retenues.length === 0) return;
    try {
      await envoyer.mutateAsync({
        class_id: saisie.class_id,
        confirm_capacity: depasser.current,
        ...(changement
          ? {
              enrollment_ids: retenues.map((ligne) => ligne.id),
              effective_date: saisie.date,
              reason: saisie.reason,
            }
          : {
              student_ids: retenues.map((ligne) => ligne.student.id),
              enrollment_date: saisie.date,
            }),
      });
    } catch (erreur) {
      if (erreur instanceof ErreurApi && erreur.code === "CLASS_FULL") {
        setPleine(erreur.message);
        return;
      }
      throw erreur;
    } finally {
      depasser.current = false;
    }
  }

  // Une classe n'existe que dans son année : changer d'année l'efface, et
  // changer d'origine repart d'une sélection complète.
  const { setValue, subscribe } = formulaire;
  React.useEffect(
    () =>
      subscribe({
        formState: { values: true },
        callback: ({ name }) => {
          if (name === "source_year") setValue("source_class", "");
          if (name === "target_year") setValue("class_id", "");
          if (name === "source_year" || name === "source_class") {
            setExclus(new Set());
          }
        },
      }),
    [setValue, subscribe],
  );

  const optionsAnnees = annees.map(({ id, name }) => ({
    valeur: id,
    libelle: name,
  }));
  const ouvertes = annees
    .filter(({ status }) => status === "active" || status === "planned")
    .map(({ id, name }) => ({ valeur: id, libelle: name }));
  const cible = classesCible.find((classe) => classe.id === class_id);
  const champCible = (
    <ChampChoix
      nom="class_id"
      libelle={textes.cible}
      options={optionsClasses(classesCible, source_class)}
      invite="Choisir la classe"
    />
  );
  const nombre = pluriel(retenues.length, "élève", "élèves");
  const libelleAction =
    retenues.length === 0
      ? changement
        ? "Changer de classe"
        : "Réinscrire"
      : `${changement ? "Changer" : "Réinscrire"} ${nombre}`;
  const actions = (
    <ActionsFormulaire
      libelle={libelleAction}
      surAnnulation={() => router.push("/eleves/inscriptions")}
      desactive={retenues.length === 0}
    />
  );

  return (
    <CorpsPage largeur="formulaire">
      <EntetePage
        titre={textes.titre}
        parent={{ href: "/eleves/inscriptions", libelle: "Inscriptions" }}
      />
      <Formulaire
        formulaire={formulaire}
        surEnvoi={soumettre}
        correspondances={{ enrollment_date: "date", effective_date: "date" }}
        ref={refFormulaire}
        className="gap-8"
      >
        <SectionPage titre="Classes" aide={textes.aide} className="gap-4">
          <RangeeChamps>
            {changement ? null : (
              <ChampChoix
                nom="source_year"
                libelle="Année d'origine"
                options={optionsAnnees}
              />
            )}
            <ChampChoix
              nom="source_class"
              libelle={textes.source}
              options={classesSource.map((classe) => ({
                valeur: classe.id,
                libelle: classe.display_name,
              }))}
              invite="Choisir la classe"
            />
            {changement ? champCible : null}
          </RangeeChamps>
          {changement ? null : (
            <RangeeChamps>
              <ChampChoix
                nom="target_year"
                libelle="Année d'accueil"
                options={ouvertes}
              />
              {champCible}
            </RangeeChamps>
          )}
          {sansClasse ? (
            <Alerte
              titre={`L'année ${annees.find(({ id }) => id === anneeCible)?.name ?? "choisie"} n'a pas encore de classe.`}
              action={
                peut("academic.class.manage") ? (
                  <Button asChild variant="secondary">
                    <Link
                      href={`/scolarite/classes?${PARAMETRE_ANNEE}=${anneeCible}`}
                    >
                      Créer les classes
                    </Link>
                  </Button>
                ) : undefined
              }
            >
              Ses classes doivent exister avant d&apos;y inscrire des élèves.
            </Alerte>
          ) : null}
          <ChampDate nom="date" libelle={textes.date} max={aujourdhui()} />
          {changement ? (
            <ChampZoneTexte nom="reason" libelle="Motif" lignes={2} />
          ) : null}
        </SectionPage>

        {source_class ? (
          <SectionPage
            titre="Élèves"
            aide="Décochez les élèves qui ne sont pas concernés."
          >
            <EtatLecture
              lecture={eleves}
              titreErreur="Les élèves n'ont pas pu être chargés."
              estVide={() => lignes.length === 0}
              vide={<EmptyState title={textes.vide} />}
            >
              {() => (
                <>
                  {tronquee ? (
                    <Alerte ton="attention" titre="Cent élèves au plus à la fois.">
                      Recommencez l&apos;opération pour les suivants.
                    </Alerte>
                  ) : null}
                  <ul className="flex flex-col">
                    {lignes.map((ligne) => {
                      const id = `eleve-${ligne.id}`;
                      return (
                        <li
                          key={ligne.id}
                          className="flex min-h-11 items-center gap-3 border-b border-separateur last:border-b-0 md:min-h-9"
                        >
                          <Checkbox
                            id={id}
                            checked={!exclus.has(ligne.id)}
                            onCheckedChange={(coche) =>
                              setExclus((avant) => {
                                const suivant = new Set(avant);
                                if (coche === true) suivant.delete(ligne.id);
                                else suivant.add(ligne.id);
                                return suivant;
                              })
                            }
                          />
                          <label
                            htmlFor={id}
                            className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 py-2 text-small"
                          >
                            <Initiales nom={ligne.student.display_name} />
                            <span className="flex min-w-0 flex-1 flex-wrap items-baseline justify-between gap-x-4">
                              <span className="font-medium break-words text-texte-1">
                                {ligne.student.display_name}
                              </span>
                              <span className="text-caption text-texte-2 tabular">
                                {ligne.student.matricule}
                              </span>
                            </span>
                          </label>
                        </li>
                      );
                    })}
                  </ul>
                </>
              )}
            </EtatLecture>
          </SectionPage>
        ) : null}

        {source_class && lignes.length > 0 ? (
          <BarreActions
            resume={`${retenues.length} sur ${pluriel(lignes.length, "élève", "élèves")}${
              cible?.capacity
                ? ` · ${cible.display_name} : ${cible.student_count} sur ${cible.capacity} places`
                : ""
            }`}
          >
            {actions}
          </BarreActions>
        ) : (
          // Rien à résumer : la barre flottante ne ferait que cacher la page.
          actions
        )}
      </Formulaire>
      <ConfirmDialog
        open={pleine !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setPleine(null);
        }}
        title="Dépasser la capacité de la classe ?"
        description={pleine}
        confirmLabel="Continuer quand même"
        cancelLabel="Revoir la sélection"
        onConfirm={() => {
          depasser.current = true;
          setPleine(null);
          refFormulaire.current?.requestSubmit();
        }}
      />
    </CorpsPage>
  );
}
