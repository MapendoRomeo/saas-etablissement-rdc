"use client";

/**
 * Vérification d'un cycle (UX-HR-05 et UX-HR-06) : le net et le parcours, les
 * anomalies, puis le livre de paie. Calcul, approbation et versement sont trois
 * actions de trois personnes ; l'obstacle est expliqué dans le parcours.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import {
  Ban,
  Calculator,
  FilePen,
  HandCoins,
  Lock,
  Printer,
  UserMinus,
} from "lucide-react";
import { toast } from "sonner";
import { Alerte } from "@/components/patterns/alerte";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  AvisMontantsMasques,
  STATUTS_CYCLE,
  StatutDuCycle,
  titreDuCycle,
} from "@/features/paie/affichage";
import { SectionConstats } from "@/features/paie/constats";
import { DialogueApprobation, FeuilleVersement } from "@/features/paie/decisions";
import { FeuilleEcarter } from "@/features/paie/ecartes";
import {
  FeuilleExceptionnelle,
  SectionExceptionnels,
  type SaisieExceptionnelle,
} from "@/features/paie/exceptionnels";
import { DialogueMotif } from "@/features/cash/motif";
import { PieceDuVersement } from "@/features/paie/piece";
import { SectionRecuperation } from "@/features/paie/recuperation";
import { SectionSommesRemises, phraseTauxDate } from "@/features/paie/remise";
import { DialogueJours, RappelVariables } from "@/features/paie/reprise";
import { ResumeCycle } from "@/features/paie/resume-cycle";
import { LivreDePaie } from "@/features/paie/tableau-paie";
import type { CycleDetail, EmployeRef, Exclusion } from "@/features/paie/types";
import { SectionRestesDus } from "@/features/paie/versement-fiche";
import { useEcriture, useLecture, type ErreurApi } from "@/lib/api/requetes";
import { formatDate, formatDateHeure } from "@/lib/format";

const AIDE_MOTIF = "Il reste visible dans l'historique du cycle.";

type Ouverture =
  | {
      type:
        | "approbation"
        | "versement"
        | "annulation"
        | "correction"
        | "jours"
        | "ecarter"
        | "cloture"
        | "impression";
    }
  | { type: "exclusion"; employe: EmployeRef }
  | { type: "somme"; employe: EmployeRef | null }
  | null;

type SaisieCalcul = {
  version: number;
  exclusions?: { employee_id: string; reason: string }[];
  inclusions?: SaisieExceptionnelle[];
  withdrawn_inclusions?: string[];
  working_days?: string;
};

/** Ce que le parcours ne dit pas ; tout, pour un cycle annulé qui n'en a plus. */
function historique(cycle: CycleDetail) {
  const taux = cycle.exchange_rate;
  const annule = cycle.status === "cancelled";
  const parLe = (nom: string | undefined, date: string | null) =>
    nom && date ? `${nom}, le ${formatDateHeure(date)}` : null;
  return [
    annule && {
      libelle: "Préparé par",
      valeur: parLe(cycle.created_by.label, cycle.created_at),
    },
    annule && cycle.calculated_at && {
      libelle: "Dernier calcul",
      valeur: formatDateHeure(cycle.calculated_at),
    },
    annule && taux && {
      libelle: "Taux figé",
      valeur: phraseTauxDate(taux),
    },
    annule && cycle.approved_by && {
      libelle: "Approuvé par",
      valeur: parLe(cycle.approved_by.label, cycle.approved_at),
    },
    cycle.approval_exception_reason && {
      libelle: "Exception motivée",
      valeur: cycle.approval_exception_reason,
    },
    cycle.payment_exception_reason && {
      libelle: "Versé par la personne qui l'a préparé",
      valeur: cycle.payment_exception_reason,
    },
    cycle.payment && {
      libelle: "Versement",
      valeur: (
        <span className="flex flex-col items-start gap-2">
          {`${formatDate(cycle.payment.payment_date)}, ${cycle.payment.method}, référence ${cycle.payment.reference}`}
          <PieceDuVersement id={cycle.payment.document_id} />
        </span>
      ),
    },
    cycle.cancelled_by && {
      libelle: "Annulé par",
      valeur: parLe(cycle.cancelled_by.label, cycle.cancelled_at),
    },
    cycle.cancel_reason && {
      libelle: "Motif d'annulation",
      valeur: cycle.cancel_reason,
    },
  ].filter((element) => typeof element === "object" && element !== null);
}

function SectionExclusions({
  exclusions,
  surRetour,
  enCours,
}: {
  exclusions: readonly Exclusion[];
  surRetour?: (employe: EmployeRef) => void;
  enCours: boolean;
}) {
  if (exclusions.length === 0) return null;
  return (
    <SectionPage titre={`Employés écartés (${exclusions.length})`}>
      <ul className="flex flex-col">
        {exclusions.map(({ employee, reason, excluded_by }) => (
          <li
            key={employee.id}
            className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-separateur py-3 text-small last:border-b-0"
          >
            <Initiales nom={employee.display_name} />
            <div className="min-w-0 flex-1 basis-60">
              <p className="font-medium">{employee.display_name}</p>
              <p className="text-texte-2">
                {reason}, par {excluded_by.label}
              </p>
            </div>
            {surRetour ? (
              <Button
                variant="ghost"
                size="sm"
                disabled={enCours}
                onClick={() => surRetour(employee)}
                aria-label={`Réintégrer ${employee.display_name}`}
              >
                Réintégrer
              </Button>
            ) : null}
          </li>
        ))}
      </ul>
    </SectionPage>
  );
}

export function EcranCycle({ id }: { id: string }) {
  const lecture = useLecture<CycleDetail>(`/payroll/runs/${id}`);
  if (lecture.data) {
    return (
      <FicheCycle cycle={lecture.data} relire={() => void lecture.refetch()} />
    );
  }
  return (
    <CorpsPage>
      <EntetePage titre="Cycle de paie" />
      <EtatLecture
        lecture={lecture}
        titreErreur="Ce cycle n'a pas pu être chargé."
        chargement={<SkeletonTable rows={8} columns={6} />}
      >
        {() => null}
      </EtatLecture>
    </CorpsPage>
  );
}

function FicheCycle({
  cycle,
  relire,
}: {
  cycle: CycleDetail;
  relire: () => void;
}) {
  const router = useRouter();
  const [ouverture, setOuverture] = React.useState<Ouverture>(null);
  const fermer = () => setOuverture(null);
  const { actions } = cycle;
  const chemin = `/payroll/runs/${cycle.id}`;

  const calculer = useEcriture<SaisieCalcul, CycleDetail>({
    chemin: `${chemin}/calculate`,
    // Écarter un employé change aussi ce que ce cycle reprend du mois.
    invalide: ["/payroll/runs", "/payroll/variables"],
    apresSucces: (resultat) =>
      toast.success(
        resultat.blocking_count > 0
          ? "Calcul terminé, avec des points à corriger."
          : "Paie calculée.",
      ),
  });
  const inverse = cycle.reverses_run_id !== null;
  // Approuvé ou versé, il s'annule par un cycle inverse qu'une autre personne
  // approuve ; sinon, d'un geste.
  const definitif = !["draft", "calculated"].includes(cycle.status);
  const annuler = useEcriture<string, CycleDetail>({
    chemin: `${chemin}/cancel`,
    corps: (reason) => ({ reason, version: cycle.version }),
    invalide: ["/payroll"],
    apresSucces: (resultat) => {
      toast.success(
        inverse
          ? "Demande retirée."
          : definitif
            ? "Annulation demandée. Elle attend l'accord d'une autre personne."
            : "Cycle annulé.",
      );
      if (resultat.id !== cycle.id) {
        router.push(`/personnel/paie/${resultat.id}`);
      }
    },
  });
  const corriger = useEcriture<string, CycleDetail>({
    chemin: `${chemin}/correct`,
    corps: (reason) => ({ reason }),
    invalide: ["/payroll/runs"],
    apresSucces: (correctif) => router.push(`/personnel/paie/${correctif.id}`),
  });

  const cloturer = useEcriture<void, CycleDetail>({
    chemin: `${chemin}/close`,
    corps: () => ({ version: cycle.version }),
    invalide: ["/payroll/runs"],
    succes: "Paie clôturée.",
    apresSucces: fermer,
  });

  const exclusions = cycle.exclusions.map(({ employee, reason }) => ({
    employee_id: employee.id,
    reason,
  }));
  const modifiable = actions.calculate.visible;
  // Une somme se relit avant d'être approuvée : il faut voir les salaires.
  const sommes = modifiable && cycle.amounts_visible;
  const ecarter = (employe: EmployeRef) =>
    setOuverture({ type: "exclusion", employe });
  const retirerSomme = ({ id }: EmployeRef) =>
    calculer.mutate({ version: cycle.version, withdrawn_inclusions: [id] });
  const recalculer = () => calculer.mutate({ version: cycle.version });

  const boutonCalcul = modifiable ? (
    <Button
      variant={
        cycle.status === "draft" || !actions.approve.visible
          ? "primary"
          : "secondary"
      }
      loading={calculer.isPending}
      loadingText="Calcul en cours…"
      onClick={recalculer}
    >
      <Calculator aria-hidden="true" className="size-4.5" />
      {cycle.status === "draft" ? "Calculer la paie" : "Recalculer"}
    </Button>
  ) : null;
  const decision = actions.approve.visible
    ? {
        ...actions.approve,
        libelle: inverse ? "Approuver l'annulation" : "Approuver le cycle",
        type: "approbation" as const,
      }
    : actions.pay.visible
      ? {
          ...actions.pay,
          libelle: "Enregistrer le versement",
          type: "versement" as const,
        }
      : null;
  const { libelle, ton, icone } = STATUTS_CYCLE[cycle.status];
  const suivi = historique(cycle);

  return (
    <CorpsPage>
      <EntetePage
        titre={titreDuCycle(cycle)}
        contexte={[
          <StatusBadge key="statut" tone={ton} icon={icone}>
            {libelle}
          </StatusBadge>,
          cycle.corrects_run_id ? "Cycle correctif" : null,
          inverse ? "Cycle inverse" : null,
        ]}
        actions={
          // Sur un petit téléphone, les boutons passent à la ligne.
          <div className="flex max-w-[calc(100vw-2rem)] flex-wrap items-center gap-2">
            {boutonCalcul}
            {decision ? (
              <Button
                disabled={!decision.allowed || calculer.isPending}
                aria-describedby={
                  decision.reason ? "obstacle-decision" : undefined
                }
                onClick={() => setOuverture({ type: decision.type })}
              >
                {decision.libelle}
              </Button>
            ) : null}
            <MenuActions
              contour
              libelle="Autres actions sur ce cycle"
              actions={[
                modifiable && {
                  libelle: "Écarter des employés…",
                  icone: UserMinus,
                  surChoix: () => setOuverture({ type: "ecarter" }),
                },
                sommes && {
                  libelle: "Verser une somme exceptionnelle…",
                  icone: HandCoins,
                  surChoix: () => setOuverture({ type: "somme", employe: null }),
                },
                // Une paie annulée garde les fiches qu'elle a émises.
                cycle.paid_at !== null &&
                  cycle.amounts_visible && {
                    libelle: "Imprimer toutes les fiches",
                    icone: Printer,
                    surChoix: () => setOuverture({ type: "impression" }),
                  },
                actions.close.visible && {
                  libelle: "Clôturer cette paie…",
                  icone: Lock,
                  desactivee: !actions.close.allowed,
                  surChoix: () => setOuverture({ type: "cloture" }),
                },
                actions.correct.visible && {
                  libelle: "Ouvrir un cycle correctif…",
                  icone: FilePen,
                  desactivee: !actions.correct.allowed,
                  surChoix: () => setOuverture({ type: "correction" }),
                },
                actions.cancel.visible && {
                  libelle: inverse
                    ? "Retirer la demande…"
                    : definitif
                      ? "Demander l'annulation…"
                      : "Annuler ce cycle…",
                  icone: Ban,
                  destructive: true,
                  surChoix: () => setOuverture({ type: "annulation" }),
                },
              ]}
            />
          </div>
        }
      />

      {calculer.error ? (
        <EchecCalcul erreur={calculer.error} relire={relire} />
      ) : null}
      {cycle.status === "cancelled" ? (
        <Alerte
          ton="attention"
          titre={inverse ? "Cette demande est retirée" : "Ce cycle est annulé"}
          action={
            cycle.reversal ? (
              <Button asChild variant="secondary">
                <Link href={`/personnel/paie/${cycle.reversal.id}`}>
                  Voir l&apos;annulation
                </Link>
              </Button>
            ) : undefined
          }
        >
          {cycle.cancel_reason}
        </Alerte>
      ) : cycle.reversal ? (
        <Alerte
          ton="attention"
          titre="L'annulation de ce cycle est demandée"
          action={
            <Button asChild variant="secondary">
              <Link href={`/personnel/paie/${cycle.reversal.id}`}>
                Voir la demande
              </Link>
            </Button>
          }
        >
          Par {cycle.reversal.created_by.label} : {cycle.reversal.reason}. Rien
          n&apos;est versé ni corrigé avant la décision d&apos;une autre
          personne.
        </Alerte>
      ) : null}
      {cycle.reverses && cycle.status !== "cancelled" ? (
        <Alerte
          ton="info"
          titre={
            cycle.status === "applied"
              ? "Cette paie est annulée"
              : "Mêmes personnes, montants opposés"
          }
          action={
            <Button asChild variant="secondary">
              <Link href={`/personnel/paie/${cycle.reverses.id}`}>
                Voir la paie d&apos;origine
              </Link>
            </Button>
          }
        >
          Motif : {cycle.correction_reason}.{" "}
          {cycle.status === "applied"
            ? "Les deux cycles se compensent : ce mois est libre pour une nouvelle paie."
            : "La paie d'origine reste valable tant que cette annulation n'est pas approuvée."}
        </Alerte>
      ) : null}
      {cycle.corrects_run_id ? (
        <Alerte
          ton="info"
          titre="Cycle correctif"
          action={
            <Button asChild variant="secondary">
              <Link href={`/personnel/paie/${cycle.corrects_run_id}`}>
                Voir le cycle d&apos;origine
              </Link>
            </Button>
          }
        >
          Motif : {cycle.correction_reason}. Seul l&apos;écart avec ce qui a
          déjà été réglé est versé ; aucune nouvelle avance n&apos;est retenue.
        </Alerte>
      ) : null}
      <ResumeCycle
        cycle={cycle}
        obstacle={
          decision?.reason
            ? {
                id: "obstacle-decision",
                titre:
                  decision.type === "approbation"
                    ? inverse
                      ? "Vous ne pouvez pas approuver cette annulation"
                      : "Vous ne pouvez pas approuver ce cycle"
                    : "Vous ne pouvez pas verser ce cycle",
                raison: decision.reason,
              }
            : null
        }
      />
      {cycle.amounts_visible ? null : (
        <AvisMontantsMasques totaux={cycle.totals_visible} />
      )}
      <SectionRestesDus cycle={cycle} />
      <SectionSommesRemises sommes={cycle.payouts} />
      <SectionRecuperation cycle={cycle} />
      {modifiable ? (
        <RappelVariables
          cycle={cycle}
          surJours={() => setOuverture({ type: "jours" })}
        />
      ) : null}

      {cycle.status === "draft" ? null : (
        <>
          <SectionConstats
            constats={cycle.findings}
            actions={
              modifiable
                ? {
                    ecarter,
                    verserSomme: sommes
                      ? (employe) => setOuverture({ type: "somme", employe })
                      : undefined,
                    retirerSomme,
                    jours: () => setOuverture({ type: "jours" }),
                  }
                : undefined
            }
          />
          {cycle.employee_count > 0 ? (
            <LivreDePaie
              cycle={cycle}
              surExclusion={modifiable ? ecarter : undefined}
            />
          ) : null}
        </>
      )}

      <SectionExceptionnels
        sommes={cycle.exceptional_payments}
        enCours={calculer.isPending}
        surRetrait={modifiable ? retirerSomme : undefined}
      />
      <SectionExclusions
        exclusions={cycle.exclusions}
        enCours={calculer.isPending}
        surRetour={
          modifiable
            ? (employe) =>
                calculer.mutate({
                  version: cycle.version,
                  exclusions: exclusions.filter(
                    ({ employee_id }) => employee_id !== employe.id,
                  ),
                })
            : undefined
        }
      />
      {cycle.corrections.length > 0 ? (
        <SectionPage titre="Cycles correctifs">
          <ul className="flex flex-col">
            {cycle.corrections.map((correctif) => (
              <li
                key={correctif.id}
                className="relative flex min-h-13 items-center justify-between gap-4 border-b border-separateur text-small last:border-b-0 hover:bg-survol"
              >
                <Link
                  href={`/personnel/paie/${correctif.id}`}
                  className="font-medium after:absolute after:inset-0"
                >
                  {correctif.period_label}
                </Link>
                <StatutDuCycle statut={correctif.status} />
              </li>
            ))}
          </ul>
        </SectionPage>
      ) : null}
      {suivi.length > 0 ? (
        <SectionPage titre="Suivi" className="max-w-fiche">
          <ListeDefinitions elements={suivi} />
        </SectionPage>
      ) : null}

      <DialogueJours
        cycle={cycle}
        ouvert={ouverture?.type === "jours"}
        surFermeture={fermer}
        surEnvoi={(working_days) =>
          calculer.mutateAsync({ version: cycle.version, working_days })
        }
      />
      <FeuilleEcarter
        cycle={cycle}
        ouverte={ouverture?.type === "ecarter"}
        surFermeture={fermer}
        surEnvoi={(ajouts) =>
          calculer.mutateAsync({
            version: cycle.version,
            exclusions: [...exclusions, ...ajouts],
          })
        }
      />
      <FeuilleExceptionnelle
        cycle={cycle}
        employe={ouverture?.type === "somme" ? ouverture.employe : null}
        ouverte={ouverture?.type === "somme"}
        surFermeture={fermer}
        surEnvoi={(somme) =>
          calculer.mutateAsync({ version: cycle.version, inclusions: [somme] })
        }
      />
      <Sheet
        open={ouverture?.type === "impression"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        <SheetContent
          titre={`Fiches de paie, ${cycle.period_label.toLowerCase()}`}
          description="Une fiche par employé, chacune sur ses pages."
          className="md:max-w-dialog-lg"
        >
          <ApercuDocument
            chemin={`${chemin}/payslips/pdf`}
            titre={`Toutes les fiches de paie, ${cycle.period_label.toLowerCase()}`}
            nomFichier={`fiches-de-paie-${cycle.period_start.slice(0, 7)}.pdf`}
          />
        </SheetContent>
      </Sheet>
      <ConfirmDialog
        open={ouverture?.type === "cloture"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
        title="Clôturer cette paie"
        description="Plus aucun versement ni virement revenu ne pourra y être noté, et rien ne la rouvre. Une erreur se règle par un cycle correctif."
        confirmLabel="Clôturer la paie"
        loadingLabel="Clôture…"
        loading={cloturer.isPending}
        error={cloturer.error?.message}
        onConfirm={() => cloturer.mutate()}
      />
      <DialogueApprobation
        cycle={cycle}
        ouvert={ouverture?.type === "approbation"}
        surFermeture={fermer}
      />
      <FeuilleVersement
        cycle={cycle}
        ouverte={ouverture?.type === "versement"}
        surFermeture={fermer}
      />
      <DialogueMotif
        ouvert={ouverture?.type === "annulation"}
        surFermeture={fermer}
        titre={
          inverse
            ? "Retirer cette demande d'annulation"
            : definitif
              ? "Demander l'annulation de cette paie"
              : "Annuler ce cycle"
        }
        description={
          inverse
            ? "La paie d'origine reste valable, comme si rien n'avait été demandé."
            : definitif
              ? "Un cycle inverse est préparé, aux montants opposés. Rien ne change avant qu'une autre personne l'approuve ; les salaires déjà versés seront alors à récupérer."
              : "Le cycle reste consultable avec votre motif. Le mois redevient libre pour un nouveau cycle."
        }
        aide={AIDE_MOTIF}
        action={
          inverse
            ? "Retirer la demande"
            : definitif
              ? "Demander l'annulation"
              : "Annuler le cycle"
        }
        actionEnCours="Enregistrement…"
        retour={inverse ? "Garder la demande" : "Garder le cycle"}
        destructif
        surEnvoi={annuler.mutateAsync}
      />
      <DialogueMotif
        ouvert={ouverture?.type === "correction"}
        surFermeture={fermer}
        titre="Ouvrir un cycle correctif"
        description="Le cycle versé ne change pas. Le correctif recalcule le même mois et ne règle que l'écart, après une nouvelle approbation."
        libelle="Raison de la correction"
        aide={AIDE_MOTIF}
        action="Ouvrir le correctif"
        actionEnCours="Ouverture…"
        surEnvoi={corriger.mutateAsync}
      />
      <DialogueMotif
        ouvert={ouverture?.type === "exclusion"}
        surFermeture={fermer}
        titre={
          ouverture?.type === "exclusion"
            ? `Écarter ${ouverture.employe.display_name} de ce cycle`
            : ""
        }
        description={`${
          cycle.corrects_run_id
            ? "Ce correctif ne changera rien pour cet employé : ce qu'il a déjà reçu lui reste."
            : "Cet employé ne sera pas payé pour ce mois."
        } Le cycle est recalculé aussitôt.`}
        aide={AIDE_MOTIF}
        action="Écarter et recalculer"
        actionEnCours="Calcul en cours…"
        surEnvoi={(reason) =>
          ouverture?.type === "exclusion"
            ? calculer.mutateAsync({
                version: cycle.version,
                exclusions: [
                  ...exclusions,
                  { employee_id: ouverture.employe.id, reason },
                ],
              })
            : Promise.resolve()
        }
      />
    </CorpsPage>
  );
}

function EchecCalcul({
  erreur,
  relire,
}: {
  erreur: ErreurApi;
  relire: () => void;
}) {
  return (
    <Alerte
      ton="danger"
      titre={erreur.message}
      action={
        erreur.code === "VERSION_CONFLICT" ? (
          <Button variant="secondary" onClick={relire}>
            Recharger le cycle
          </Button>
        ) : erreur.code === "EXCHANGE_RATE_REQUIRED" ? (
          <Button asChild variant="secondary">
            <Link href="/finances/taux">Ouvrir les taux de change</Link>
          </Button>
        ) : undefined
      }
    >
      {erreur.requestId ? `Référence : ${erreur.requestId}` : null}
    </Alerte>
  );
}
