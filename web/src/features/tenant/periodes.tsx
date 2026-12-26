"use client";

import * as React from "react";
import {
  CalendarClock,
  Check,
  Lock,
  LockOpen,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  DialogueMotif,
  type DemandeMotif,
} from "@/features/tenant/dialogue-motif";
import { versDateLocale } from "@/features/tenant/fuseau";
import { STATUTS_PERIODE, dateCourte } from "@/features/tenant/libelles";
import { FormulaireSaisieNotes } from "@/features/tenant/saisie-notes";
import type {
  Annee,
  ManquePeriode,
  Periode,
  StatutPeriode,
} from "@/features/tenant/types";
import { useDialogue } from "@/features/tenant/use-dialogue";
import { ErreurApi, useEcriture } from "@/lib/api/requetes";
import { useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

/** Lectures à refaire quand le calendrier change, session comprise. */
export const LECTURES_CALENDRIER = [
  "/academics/years",
  "/school/setup",
  "/me",
];

const APPARENCE: Partial<Record<StatutPeriode, [StatusTone, LucideIcon]>> = {
  open: ["success", LockOpen],
  closed: ["neutral", Check],
  locked: ["neutral", Lock],
};

function StatutDePeriode({ statut }: { statut: StatutPeriode }) {
  const [ton, icone] = APPARENCE[statut] ?? [];
  return (
    <Statut ton={ton} icone={icone}>
      {STATUTS_PERIODE[statut]}
    </Statut>
  );
}

type Changement = {
  periode: Periode;
  status: StatutPeriode;
  reason?: string;
  /** La direction sait que des bulletins publiés s'appuient sur la période. */
  accept_published?: true;
  succes: string;
};

/** Confirmation en attente : clôture, verrouillage ou suppression. */
type Confirmation = {
  titre: string;
  consequence: React.ReactNode;
  action: string;
  enCours: string;
  destructive?: boolean;
  confirmer: () => void;
};

/** L'école n'a pas encore de quoi noter : chaque manque mène à l'écran qui le comble. */
function RefusPeriode({ erreur }: { erreur: ErreurApi }) {
  const { missing: manques } = (erreur.data ?? {}) as {
    missing?: ManquePeriode[];
  };
  if (erreur.code !== "PERIOD_NOT_READY" || !manques) {
    return (
      <p role="alert" className="text-small text-danger">
        {erreur.message}
      </p>
    );
  }
  return (
    <Alerte ton="danger" titre={erreur.message}>
      <ul className="flex flex-wrap gap-x-4 gap-y-1">
        {manques.map(({ code, label, href }) => (
          <li key={code}>
            <Link
              href={href}
              className="font-medium text-action underline-offset-4 hover:underline"
            >
              {label}
            </Link>
          </li>
        ))}
      </ul>
    </Alerte>
  );
}

export function TableauPeriodes({
  annee,
  gerable,
}: {
  annee: Annee;
  gerable: boolean;
}) {
  const { timezone } = useSession().tenant;
  const confirmation = useDialogue<Confirmation>();
  const demande = useDialogue<DemandeMotif>();
  const saisie = useDialogue<Periode>();
  const changer = useEcriture<Changement, Periode>({
    chemin: ({ periode }) => `/academics/periods/${periode.id}/status`,
    corps: ({ status, reason, accept_published }) => ({
      status,
      reason,
      accept_published,
    }),
    invalide: LECTURES_CALENDRIER,
    succes: (_periode, { succes }) => succes,
    apresSucces: confirmation.fermer,
  });
  const supprimer = useEcriture<Periode>({
    methode: "DELETE",
    chemin: ({ id }) => `/academics/periods/${id}`,
    corps: () => undefined,
    invalide: LECTURES_CALENDRIER,
    succes: (_reponse, { name }) => `« ${name} » est supprimée.`,
    apresSucces: confirmation.fermer,
  });
  const erreur = changer.error ?? supprimer.error;
  const enAttente = changer.isPending || supprimer.isPending;
  const ouvrable = annee.status === "active";
  const modifiable = annee.status === "active" || annee.status === "planned";

  function confirmer(suite: Confirmation) {
    changer.reset();
    supprimer.reset();
    confirmation.ouvrir(suite);
  }

  function fenetre(periode: Periode): string {
    const debut = versDateLocale(periode.grading_open_at, timezone);
    const fin = versDateLocale(periode.grading_close_at, timezone);
    if (debut && fin) return `${dateCourte(debut)} – ${dateCourte(fin)}`;
    if (debut) return `Dès le ${dateCourte(debut)}`;
    if (fin) return `Jusqu'au ${dateCourte(fin)}`;
    return "Tant qu'elle est ouverte";
  }

  /**
   * Retour en arrière, avec un motif. Si des bulletins publiés s'appuient sur la
   * période, l'API refuse d'abord en disant combien ; le même dialogue, motif gardé,
   * propose alors de continuer en le sachant.
   */
  function revenir(
    retour: Omit<DemandeMotif, "confirmer">,
    changement: Omit<Changement, "reason" | "accept_published">,
    prevenue = false,
  ) {
    demande.ouvrir({
      ...retour,
      action: prevenue ? `${retour.action} quand même` : retour.action,
      confirmer: async (reason) => {
        try {
          await changer.mutateAsync({
            ...changement,
            reason,
            ...(prevenue ? { accept_published: true } : {}),
          });
        } catch (erreur) {
          if (
            erreur instanceof ErreurApi &&
            erreur.code === "REPORTCARDS_PUBLISHED"
          ) {
            revenir(retour, changement, true);
          }
          throw erreur;
        }
      },
    });
  }

  function cloturer(periode: Periode) {
    const restantes = periode.unpublished_count ?? 0;
    confirmer({
      titre: `Clôturer « ${periode.name} » ?`,
      consequence: (
        <>
          <p>
            La saisie des notes s&apos;arrête. Une note déjà publiée se corrige
            encore, avec un motif.
          </p>
          {restantes > 0 ? (
            <p className="text-alerte">
              {restantes === 1
                ? "Les notes d'une évaluation ne sont pas publiées."
                : `Les notes de ${restantes} évaluations ne sont pas publiées.`}
            </p>
          ) : null}
        </>
      ),
      action: "Clôturer la période",
      enCours: "Clôture…",
      confirmer: () =>
        changer.mutate({
          periode,
          status: "closed",
          succes: `« ${periode.name} » est clôturée.`,
        }),
    });
  }

  /** Étape naturelle suivante, proposée directement sur la ligne. */
  function actionDirecte(periode: Periode) {
    if (!ouvrable) return null;
    if (periode.status === "planned") {
      return (
        <Button
          variant="ghost"
          size="sm"
          aria-label={`Ouvrir « ${periode.name} »`}
          disabled={enAttente}
          onClick={() => {
            changer.reset();
            supprimer.reset();
            changer.mutate({
              periode,
              status: "open",
              succes: `« ${periode.name} » est ouverte à la saisie des notes.`,
            });
          }}
        >
          Ouvrir
        </Button>
      );
    }
    if (periode.status === "open") {
      return (
        <Button
          variant="ghost"
          size="sm"
          aria-label={`Clôturer « ${periode.name} »`}
          onClick={() => cloturer(periode)}
        >
          Clôturer
        </Button>
      );
    }
    return null;
  }

  function menu(periode: Periode) {
    const figee = periode.status === "closed" || periode.status === "locked";
    const vide =
      (periode.evaluation_count ?? 0) === 0 &&
      !annee.periods.some((p) => p.parent_period_id === periode.id);
    return (
      <MenuActions
        libelle={`Actions pour ${periode.name}`}
        actions={[
          modifiable &&
            !figee && {
              libelle: "Dates de saisie des notes",
              icone: CalendarClock,
              surChoix: () => saisie.ouvrir(periode),
            },
          ouvrable &&
            periode.status === "closed" && {
              libelle: "Rouvrir la période",
              icone: LockOpen,
              surChoix: () =>
                revenir(
                  {
                    titre: `Rouvrir « ${periode.name} » ?`,
                    consequence:
                      "Les enseignants pourront de nouveau saisir des notes.",
                    action: "Rouvrir la période",
                  },
                  {
                    periode,
                    status: "open",
                    succes: `« ${periode.name} » est rouverte.`,
                  },
                ),
            },
          ouvrable &&
            periode.status === "closed" && {
              libelle: "Verrouiller la période",
              icone: Lock,
              surChoix: () =>
                confirmer({
                  titre: `Verrouiller « ${periode.name} » ?`,
                  consequence:
                    "Ses notes ne pourront plus être corrigées. La déverrouiller demandera un motif.",
                  action: "Verrouiller la période",
                  enCours: "Verrouillage…",
                  confirmer: () =>
                    changer.mutate({
                      periode,
                      status: "locked",
                      succes: `« ${periode.name} » est verrouillée.`,
                    }),
                }),
            },
          ouvrable &&
            periode.status === "locked" && {
              libelle: "Déverrouiller la période",
              icone: LockOpen,
              surChoix: () =>
                revenir(
                  {
                    titre: `Déverrouiller « ${periode.name} » ?`,
                    consequence:
                      "Elle reste clôturée, mais ses notes publiées pourront de nouveau être corrigées.",
                    action: "Déverrouiller la période",
                  },
                  {
                    periode,
                    status: "closed",
                    succes: `« ${periode.name} » est déverrouillée.`,
                  },
                ),
            },
          modifiable &&
            !figee &&
            vide && {
              libelle: "Supprimer",
              icone: Trash2,
              destructive: true,
              surChoix: () =>
                confirmer({
                  titre: `Supprimer « ${periode.name} » ?`,
                  consequence:
                    "Elle ne contient aucune évaluation. Vous pourrez la recréer depuis le calendrier.",
                  action: "Supprimer la période",
                  enCours: "Suppression…",
                  destructive: true,
                  confirmer: () => supprimer.mutate(periode),
                }),
            },
        ]}
      />
    );
  }

  return (
    <>
      {erreur && !confirmation.ouvert && !demande.ouvert ? (
        <RefusPeriode erreur={erreur} />
      ) : null}
      <Tableau
        legende={`Périodes de l'année ${annee.name}`}
        lignes={annee.periods}
        cle={(periode) => periode.id}
        colonnes={[
          {
            cle: "name",
            titre: "Période",
            rendu: (periode) => (
              <span
                className={cn(
                  "text-texte-1",
                  // Au téléphone, seule la graisse distingue les niveaux.
                  periode.parent_period_id
                    ? "font-normal md:pl-5"
                    : "font-semibold",
                )}
              >
                {periode.name}
              </span>
            ),
          },
          {
            cle: "dates",
            titre: "Dates",
            rendu: (periode) => (
              <span className="tabular">
                {dateCourte(periode.start_date)} – {dateCourte(periode.end_date)}
              </span>
            ),
          },
          {
            cle: "grading",
            titre: "Saisie des notes",
            secondaire: true,
            mobile: "masquee",
            rendu: fenetre,
          },
          ...(gerable
            ? [
                {
                  cle: "evaluation_count",
                  titre: "Évaluations",
                  alignement: "droite" as const,
                  mobile: "masquee" as const,
                  rendu: (periode: Periode) => periode.evaluation_count ?? "—",
                },
              ]
            : []),
          {
            cle: "status",
            titre: "Statut",
            mobile: "valeur",
            rendu: (periode) => <StatutDePeriode statut={periode.status} />,
          },
        ]}
        actions={
          gerable
            ? (periode) => (
                <div className="flex items-center justify-end gap-1">
                  {actionDirecte(periode)}
                  {menu(periode)}
                </div>
              )
            : undefined
        }
      />
      <ConfirmDialog
        open={confirmation.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) confirmation.fermer();
        }}
        title={confirmation.objet?.titre ?? ""}
        description={confirmation.objet?.consequence}
        confirmLabel={confirmation.objet?.action ?? ""}
        loadingLabel={confirmation.objet?.enCours}
        variant={confirmation.objet?.destructive ? "destructive" : "primary"}
        loading={enAttente}
        error={erreur?.message}
        onConfirm={() => confirmation.objet?.confirmer()}
      />
      <DialogueMotif
        ouvert={demande.ouvert}
        demande={demande.objet}
        surFermeture={() => {
          demande.fermer();
          changer.reset();
        }}
      />
      <Sheet
        open={saisie.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) saisie.fermer();
        }}
      >
        {saisie.objet ? (
          <SheetContent
            titre="Dates de saisie des notes"
            description={`« ${saisie.objet.name} ». Sans date, la saisie suit l'ouverture et la clôture de la période.`}
          >
            <FormulaireSaisieNotes
              periode={saisie.objet}
              surFin={saisie.fermer}
            />
          </SheetContent>
        ) : null}
      </Sheet>
    </>
  );
}
