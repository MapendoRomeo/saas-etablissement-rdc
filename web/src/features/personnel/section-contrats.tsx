"use client";

/** Contrats et salaire d'un employé (US-08-02). */

import * as React from "react";
import { Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampDate,
  ChampMontant,
  ChampTexte,
  Formulaire,
  dateOptionnelle,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { DocumentsLies } from "@/features/documents/documents-lies";
import {
  ChampsContrat,
  SALAIRE_INVALIDE,
  enDevise,
  heuresOptionnelles,
  lireSalaire,
} from "@/features/personnel/champs-contrat";
import {
  EtatContratAffiche,
  heures,
  periode,
  pluriel,
} from "@/features/personnel/libelles";
import type {
  Contrat,
  EffetsStatut,
  Employe,
  RevisionSalaire,
} from "@/features/personnel/types";
import { ErreurApi, useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  formatDate,
  formatDecimal,
  formatMontant,
} from "@/lib/format";
import { usePermissions, useSession } from "@/lib/session";

/** Un contrat change aussi la charge, la fiche et la paie à venir. */
const A_RELIRE = ["/staff", "/payroll"];

const schemaContrat = (salaireFacultatif: boolean) =>
  z
    .object({
      contract_type_id: z.string().min(1, "Choisissez le type de contrat."),
      start_date: dateRequise("Indiquez la date de début."),
      end_date: dateOptionnelle(),
      weekly_hours: heuresOptionnelles,
      base_salary: z.string(),
      currency: z.string(),
      activate: z.boolean(),
    })
    .superRefine((saisie, contexte) => {
      if (saisie.end_date && saisie.end_date < saisie.start_date) {
        contexte.addIssue({
          code: "custom",
          path: ["end_date"],
          message: "La fin suit le début du contrat.",
        });
      }
      const omis = saisie.base_salary.trim() === "" && salaireFacultatif;
      if (!omis && lireSalaire(saisie.base_salary, saisie.currency) === null) {
        contexte.addIssue({
          code: "custom",
          path: ["base_salary"],
          message: SALAIRE_INVALIDE[enDevise(saisie.currency)],
        });
      }
    });

type SaisieContrat = z.output<ReturnType<typeof schemaContrat>>;

function FormulaireContrat({
  employe,
  contrat,
  surFin,
}: {
  employe: Employe;
  contrat: Contrat | null;
  surFin: () => void;
}) {
  const { tenant } = useSession();
  const { peut } = usePermissions();
  const peutActiver = peut("contract.update");
  // Qui ne voit pas le salaire en place ne doit pas pouvoir l'effacer.
  const salaireFacultatif = contrat !== null && !contrat.salary_visible;
  const schema = React.useMemo(
    () => schemaContrat(salaireFacultatif),
    [salaireFacultatif],
  );
  const salaire = contrat?.base_salary;
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      contract_type_id: contrat?.contract_type.id ?? "",
      start_date: contrat?.start_date ?? aujourdhui(),
      end_date: contrat?.end_date ?? "",
      weekly_hours: contrat?.weekly_hours
        ? formatDecimal(contrat.weekly_hours, 1)
        : "",
      base_salary: salaire
        ? enSaisie(salaire.amount_minor, salaire.currency)
        : "",
      currency: salaire?.currency ?? tenant.base_currency,
      activate: contrat === null && peutActiver,
    },
  });
  const enregistrer = useEcriture<SaisieContrat, Contrat>({
    methode: contrat ? "PUT" : "POST",
    chemin: contrat
      ? `/staff/contracts/${contrat.id}`
      : `/staff/employees/${employe.id}/contracts`,
    corps: ({ base_salary, currency, activate, ...saisie }) => {
      const montant =
        base_salary.trim() === ""
          ? {}
          : { base_salary_minor: lireSalaire(base_salary, currency), currency };
      return contrat
        ? { ...saisie, ...montant, version: contrat.version }
        : { ...saisie, ...montant, activate };
    },
    invalide: A_RELIRE,
    succes: (enregistre) =>
      enregistre.status === "active"
        ? "Contrat enregistré et mis en vigueur."
        : "Brouillon de contrat enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{ base_salary_minor: "base_salary" }}
    >
      <ChampsContrat salaireFacultatif={salaireFacultatif} />
      {contrat === null && peutActiver ? (
        <ChampCase
          nom="activate"
          libelle="Mettre le contrat en vigueur"
          aide="Sinon, il reste un brouillon modifiable."
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer le contrat"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function FormulaireFin({
  employe,
  contrat,
  surFin,
}: {
  employe: Employe;
  contrat: Contrat;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: z.object({
      end_date: dateRequise("Indiquez la date de fin."),
      reason: texteRequis("Indiquez le motif.", 300),
    }),
    valeurs: { end_date: aujourdhui(), reason: "" },
  });
  // Les cours retirés sont ceux qu'une fin de collaboration retirerait.
  const effets = useLecture<EffetsStatut>(
    employe.teacher ? `/staff/employees/${employe.id}/status-impact` : null,
    { parametres: { status: "terminated" } },
  );
  const cours = effets.data?.courses.length ?? 0;
  const classes = effets.data?.homerooms.length ?? 0;
  const terminer = useEcriture<
    { end_date: string; reason: string },
    Contrat & { effects: { courses_ended: number; homerooms_ended: number } }
  >({
    chemin: `/staff/contracts/${contrat.id}/end`,
    corps: (saisie) => ({ ...saisie, version: contrat.version }),
    invalide: [...A_RELIRE, "/academics/classes"],
    succes: ({ status, end_date, effects }) => {
      if (status === "draft") return "Contrat annulé, remis en brouillon.";
      if (status === "active") {
        return `Fin prévue le ${formatDate(end_date ?? "")}.`;
      }
      const retires = effects.courses_ended + effects.homerooms_ended;
      return retires > 0
        ? `Contrat terminé, ${pluriel(retires, "affectation retirée", "affectations retirées")}.`
        : "Contrat terminé.";
    },
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={terminer.mutateAsync}>
      {cours + classes > 0 || effets.error ? (
        <Alerte ton="attention" titre="Des affectations peuvent être retirées">
          Si la fin est aujourd&apos;hui ou passée et qu&apos;aucun autre
          contrat ne prend la suite,{" "}
          {[
            cours > 0 ? pluriel(cours, "cours", "cours") : null,
            classes > 0 ? pluriel(classes, "titulariat") : null,
          ]
            .filter(Boolean)
            .join(" et ") || "les cours et titulariats en place"}{" "}
          seront retirés immédiatement.
        </Alerte>
      ) : null}
      <ChampDate
        nom="end_date"
        libelle="Date de fin"
        min={contrat.start_date}
        max={contrat.end_date ?? undefined}
        aide="Une date à venir enregistre un préavis : le contrat court jusque-là."
      />
      <ChampTexte
        nom="reason"
        libelle="Motif"
        aide="Par exemple : démission, fin de mission, accord des parties."
      />
      <ActionsFormulaire
        libelle="Terminer le contrat"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

type SaisieRevision = {
  effective_date: string;
  base_salary: string;
  reason: string;
  retroactive?: boolean;
};

function FormulaireRevision({
  contrat,
  surFin,
}: {
  contrat: Contrat;
  surFin: () => void;
}) {
  const devise = (contrat.current_salary ?? contrat.base_salary)?.currency;
  const [versee, setVersee] = React.useState<{
    saisie: SaisieRevision;
    message: string;
  } | null>(null);
  const formulaire = useFormulaire({
    schema: z
      .object({
        effective_date: dateRequise("Indiquez la date d'effet."),
        base_salary: z.string(),
        reason: texteRequis("Indiquez le motif.", 300),
      })
      .superRefine((saisie, contexte) => {
        if (lireSalaire(saisie.base_salary, devise ?? "USD") === null) {
          contexte.addIssue({
            code: "custom",
            path: ["base_salary"],
            message: SALAIRE_INVALIDE[enDevise(devise ?? "USD")],
          });
        }
      }),
    valeurs: { effective_date: aujourdhui(), base_salary: "", reason: "" },
  });
  const reviser = useEcriture<
    SaisieRevision,
    { effective_date: string; runs_to_correct: { period_label: string }[] }
  >({
    chemin: `/staff/contracts/${contrat.id}/salary-revisions`,
    corps: ({ base_salary, ...saisie }) => ({
      ...saisie,
      base_salary_minor: lireSalaire(base_salary, devise ?? "USD"),
    }),
    invalide: A_RELIRE,
    succes: ({ effective_date, runs_to_correct }) =>
      runs_to_correct.length > 0
        ? "Révision enregistrée. Créez un cycle de paie correctif pour verser l'écart."
        : `Nouveau salaire à partir du ${formatDate(effective_date)}.`,
    apresSucces: surFin,
  });

  async function envoyer(saisie: SaisieRevision) {
    try {
      await reviser.mutateAsync(saisie);
    } catch (erreur) {
      if (
        erreur instanceof ErreurApi &&
        erreur.code === "SALARY_PERIOD_PAID"
      ) {
        setVersee({ saisie, message: erreur.message });
        return;
      }
      throw erreur;
    }
  }

  if (!devise) return null;
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={envoyer}
        correspondances={{ base_salary_minor: "base_salary" }}
      >
        <ChampMontant
          nom="base_salary"
          libelle="Nouveau salaire de base mensuel"
          devise={devise}
          className="max-w-60"
        />
        <ChampDate
          nom="effective_date"
          libelle="Date d'effet"
          min={contrat.start_date}
          max={contrat.end_date ?? undefined}
        />
        <ChampTexte nom="reason" libelle="Motif" />
        <ActionsFormulaire
          libelle="Enregistrer la révision"
          surAnnulation={surFin}
        />
      </Formulaire>
      <ConfirmDialog
        open={versee !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setVersee(null);
            reviser.reset();
          }
        }}
        title="Réviser une période déjà payée ?"
        description={<p>{versee?.message}</p>}
        confirmLabel="Réviser rétroactivement"
        loading={reviser.isPending}
        error={
          reviser.error && reviser.error.code !== "SALARY_PERIOD_PAID"
            ? reviser.error.message
            : undefined
        }
        onConfirm={() => {
          if (versee) reviser.mutate({ ...versee.saisie, retroactive: true });
        }}
      />
    </>
  );
}

function HistoriqueSalaire({ contrat }: { contrat: Contrat }) {
  const lecture = useLecture<{ items: RevisionSalaire[] }>(
    `/staff/contracts/${contrat.id}/salary-revisions`,
  );
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="L'historique n'a pas pu être chargé."
      chargement={<SkeletonTable rows={3} columns={2} />}
    >
      {({ items }) => (
        <ol className="flex flex-col">
          {items.map((revision) => (
            <li
              key={revision.id ?? "origine"}
              className="flex items-start justify-between gap-4 border-b border-separateur py-3 text-small last:border-b-0"
            >
              <span className="flex flex-col">
                <span className="font-medium">
                  Depuis le {formatDate(revision.effective_date)}
                </span>
                <span className="text-texte-2">
                  {revision.reason ?? "Salaire d'origine du contrat"}
                </span>
                {revision.approved_by.label ? (
                  <span className="text-caption text-texte-3">
                    Par {revision.approved_by.label}
                  </span>
                ) : null}
              </span>
              <span className="tabular whitespace-nowrap">
                {formatMontant(
                  revision.salary.amount_minor,
                  revision.salary.currency,
                )}
              </span>
            </li>
          ))}
        </ol>
      )}
    </EtatLecture>
  );
}

type Ouverture =
  | { genre: "ajout" }
  | {
      genre: "modification" | "fin" | "revision" | "historique" | "documents";
      contrat: Contrat;
    };

const TITRES: Record<Ouverture["genre"], string> = {
  ajout: "Ajouter un contrat",
  modification: "Modifier le brouillon",
  fin: "Terminer le contrat",
  revision: "Réviser le salaire",
  historique: "Historique du salaire",
  documents: "Documents du contrat",
};

export function SectionContrats({ employe }: { employe: Employe }) {
  const { peut, peutTout, souscrit } = usePermissions();
  const [ouverture, setOuverture] = React.useState<Ouverture | null>(null);
  const [aActiver, setAActiver] = React.useState<Contrat | null>(null);
  const lecture = useLecture<{ items: Contrat[] }>(
    `/staff/employees/${employe.id}/contracts`,
  );
  const enActivite =
    employe.status === "active" || employe.status === "on_leave";
  const activer = useEcriture<Contrat, Contrat>({
    chemin: ({ id }) => `/staff/contracts/${id}/activate`,
    corps: ({ version }) => ({ version }),
    invalide: A_RELIRE,
    succes: "Contrat mis en vigueur.",
    apresSucces: () => setAActiver(null),
  });
  const montants = lecture.data?.items.some((c) => c.salary_visible) ?? false;
  const ajouter =
    peut("contract.create") && enActivite ? (
      <Button
        variant="secondary"
        onClick={() => setOuverture({ genre: "ajout" })}
      >
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter un contrat
      </Button>
    ) : null;

  const colonnes: Colonne<Contrat>[] = [
    {
      cle: "contract_type",
      titre: "Type",
      rendu: (contrat) => (
        <span className="font-medium">{contrat.contract_type.name}</span>
      ),
    },
    {
      cle: "period",
      titre: "Période",
      rendu: (contrat) => periode(contrat.start_date, contrat.end_date),
    },
    {
      cle: "weekly_hours",
      titre: "Heures",
      alignement: "droite",
      mobile: "masquee",
      rendu: (contrat) => heures(contrat.weekly_hours),
    },
    ...(montants
      ? [
          {
            cle: "salary",
            titre: "Salaire de base",
            alignement: "droite" as const,
            mobile: "valeur" as const,
            rendu: (contrat: Contrat) =>
              contrat.current_salary
                ? formatMontant(
                    contrat.current_salary.amount_minor,
                    contrat.current_salary.currency,
                  )
                : "—",
          },
        ]
      : []),
    {
      cle: "state",
      titre: "État",
      rendu: (contrat) => (
        <span className="flex flex-col">
          <EtatContratAffiche etat={contrat.state} />
          {contrat.end_reason ? (
            <span className="text-caption text-texte-2">
              {contrat.end_reason}
            </span>
          ) : null}
        </span>
      ),
    },
  ];

  return (
    <SectionPage
      titre="Contrats"
      aide={
        lecture.data && lecture.data.items.length > 0 && !montants
          ? "Les salaires ne sont pas visibles avec votre rôle."
          : undefined
      }
      actions={ajouter}
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les contrats n'ont pas pu être chargés."
        chargement={<SkeletonTable rows={2} columns={4} />}
        estVide={({ items }) => items.length === 0}
        vide={
          <p className="text-small text-texte-2">
            Aucun contrat.
            {enActivite
              ? " Sans contrat en vigueur, cette personne n'entre pas dans la paie."
              : ""}
          </p>
        }
      >
        {({ items }) => (
          <Tableau
            legende={`Contrats de ${employe.display_name}`}
            lignes={items}
            cle={(contrat) => contrat.id}
            colonnes={colonnes}
            actions={(contrat) => {
              const brouillon = contrat.status === "draft";
              const ouvert =
                contrat.status === "active" || contrat.status === "suspended";
              return (
                <MenuActions
                  libelle={`Actions pour le contrat ${contrat.contract_type.name} du ${formatDate(contrat.start_date)}`}
                  actions={[
                    brouillon &&
                      enActivite &&
                      peut("contract.update") && {
                        libelle: "Mettre en vigueur",
                        surChoix: () => setAActiver(contrat),
                      },
                    brouillon &&
                      peut("contract.update") && {
                        libelle: "Modifier",
                        surChoix: () =>
                          setOuverture({ genre: "modification", contrat }),
                      },
                    ouvert &&
                      contrat.salary_visible &&
                      peut("salary.manage") && {
                        libelle: "Réviser le salaire",
                        surChoix: () =>
                          setOuverture({ genre: "revision", contrat }),
                      },
                    // Un contrat signé porte un salaire : même droit.
                    peutTout(["salary.read", "document.read"]) &&
                      souscrit("documents") && {
                        libelle: "Documents du contrat",
                        surChoix: () =>
                          setOuverture({ genre: "documents", contrat }),
                      },
                    peut("salary.read") && {
                      libelle: "Historique du salaire",
                      surChoix: () =>
                        setOuverture({ genre: "historique", contrat }),
                    },
                    ouvert &&
                      peut("contract.update") && {
                        libelle: "Terminer le contrat",
                        destructive: true,
                        surChoix: () =>
                          setOuverture({ genre: "fin", contrat }),
                      },
                  ]}
                />
              );
            }}
          />
        )}
      </EtatLecture>

      <Sheet
        open={ouverture !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setOuverture(null);
        }}
      >
        <SheetContent
          titre={ouverture ? TITRES[ouverture.genre] : ""}
          description={employe.display_name}
        >
          {ouverture?.genre === "ajout" ? (
            <FormulaireContrat
              employe={employe}
              contrat={null}
              surFin={() => setOuverture(null)}
            />
          ) : ouverture?.genre === "modification" ? (
            <FormulaireContrat
              employe={employe}
              contrat={ouverture.contrat}
              surFin={() => setOuverture(null)}
            />
          ) : ouverture?.genre === "fin" ? (
            <FormulaireFin
              employe={employe}
              contrat={ouverture.contrat}
              surFin={() => setOuverture(null)}
            />
          ) : ouverture?.genre === "revision" ? (
            <FormulaireRevision
              contrat={ouverture.contrat}
              surFin={() => setOuverture(null)}
            />
          ) : ouverture?.genre === "historique" ? (
            <HistoriqueSalaire contrat={ouverture.contrat} />
          ) : ouverture?.genre === "documents" ? (
            <DocumentsLies
              type="contract"
              id={ouverture.contrat.id}
              libelle={`${ouverture.contrat.contract_type.name} de ${employe.display_name}`}
              titre="Contrat signé et avenants"
            />
          ) : null}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={aActiver !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setAActiver(null);
            activer.reset();
          }
        }}
        title="Mettre ce contrat en vigueur ?"
        description={
          <p>
            Il ne pourra plus être modifié : une évolution passera par une
            révision du salaire ou par un nouveau contrat.
          </p>
        }
        confirmLabel="Mettre en vigueur"
        loading={activer.isPending}
        error={activer.error?.message}
        onConfirm={() => {
          if (aActiver) activer.mutate(aActiver);
        }}
      />
    </SectionPage>
  );
}
