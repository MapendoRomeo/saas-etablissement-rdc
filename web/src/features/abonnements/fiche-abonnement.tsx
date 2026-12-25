"use client";

/** Fiche d'un abonnement : conditions, modules, décisions et historique. */

import * as React from "react";
import {
  Blocks,
  CirclePause,
  CirclePlay,
  RefreshCw,
  Undo2,
  X,
} from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampRecherche,
  ChampSegmente,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  CHEMIN_ABONNEMENTS,
  EffectifAbonnement,
} from "@/features/abonnements/abonnements";
import { ChoixModules } from "@/features/abonnements/choix-modules";
import {
  STATUTS_ABONNEMENT,
  formatPrix,
  libelleEvenement,
  pluriel,
  type Abonnement,
  type EvenementAbonnement,
  type OffresEtModules,
} from "@/features/abonnements/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure } from "@/lib/format";
import { usePermissions } from "@/lib/session";

/** Motif demandé pour toute décision : il est inscrit au journal de l'école. */
export const motifRequis = z
  .string()
  .trim()
  .min(5, "Indiquez le motif, en 5 caractères au moins.")
  .max(500, "500 caractères au maximum.");

type Decision = "activate" | "suspend" | "reactivate" | "cancel" | "resume";
type Panneau = Decision | "plan" | "modules";

const DECISIONS: Record<
  Decision,
  { titre: string; bouton: string; consequence: string; succes: string }
> = {
  activate: {
    titre: "Convertir l'essai",
    bouton: "Convertir l'essai",
    consequence:
      "La première période payante commence aujourd'hui et sa facture est émise.",
    succes: "Essai converti.",
  },
  suspend: {
    titre: "Suspendre l'abonnement",
    bouton: "Suspendre l'abonnement",
    consequence:
      "L'établissement est suspendu et ses utilisateurs sont déconnectés. Aucune donnée n'est supprimée.",
    succes: "Abonnement suspendu.",
  },
  reactivate: {
    titre: "Réactiver l'abonnement",
    bouton: "Réactiver l'abonnement",
    consequence:
      "L'établissement retrouve son accès. Si la période est terminée, une nouvelle commence aujourd'hui et sera facturée.",
    succes: "Abonnement réactivé.",
  },
  cancel: {
    titre: "Résilier l'abonnement",
    bouton: "Résilier l'abonnement",
    consequence:
      "À la fin de l'abonnement, l'établissement est suspendu. Ses données sont conservées.",
    succes: "Résiliation enregistrée.",
  },
  resume: {
    titre: "Annuler la résiliation",
    bouton: "Maintenir l'abonnement",
    consequence: "L'abonnement continue et se renouvelle normalement.",
    succes: "Résiliation annulée.",
  },
};

const INVALIDE = [CHEMIN_ABONNEMENTS, "/platform/invoices", "/platform/plans"];

const schemaDecision = z.object({ reason: motifRequis, quand: z.string() });

function FormulaireDecision({
  abonnement,
  decision,
  surFin,
}: {
  abonnement: Abonnement;
  decision: Decision;
  surFin: () => void;
}) {
  const { bouton, consequence, succes } = DECISIONS[decision];
  const auChoix = decision === "cancel" && abonnement.status !== "suspended";
  const formulaire = useFormulaire({
    schema: schemaDecision,
    valeurs: { reason: "", quand: "fin" },
  });
  const decider = useEcriture<z.output<typeof schemaDecision>, Abonnement>({
    chemin: `${CHEMIN_ABONNEMENTS}/${abonnement.id}/${decision}`,
    corps: ({ reason, quand }) => ({
      reason,
      version: abonnement.version,
      immediate: auChoix && quand === "aussitot",
    }),
    invalide: INVALIDE,
    succes,
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={decider.mutateAsync}>
      <p className="text-small text-texte-2">{consequence}</p>
      {auChoix ? (
        <ChampSegmente
          nom="quand"
          libelle="Prise d'effet"
          segments={[
            {
              valeur: "fin",
              libelle: `Le ${formatDate(abonnement.current_period_end)}`,
            },
            { valeur: "aussitot", libelle: "Aussitôt" },
          ]}
        />
      ) : null}
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        aide="Inscrit au journal de l'établissement."
      />
      <ActionsFormulaire libelle={bouton} surAnnulation={surFin} />
    </Formulaire>
  );
}

const schemaOffre = z.object({
  plan_id: choixRequis("Choisissez la nouvelle offre."),
  reason: motifRequis,
});

function FormulaireChangementOffre({
  abonnement,
  surFin,
}: {
  abonnement: Abonnement;
  surFin: () => void;
}) {
  const offres = useLecture<OffresEtModules>("/platform/plans");
  const formulaire = useFormulaire({
    schema: schemaOffre,
    valeurs: { plan_id: "", reason: "" },
  });
  const changer = useEcriture<z.output<typeof schemaOffre>, Abonnement>({
    methode: "PUT",
    chemin: `${CHEMIN_ABONNEMENTS}/${abonnement.id}/plan`,
    corps: (saisie) => ({ ...saisie, version: abonnement.version }),
    invalide: INVALIDE,
    succes: "Offre changée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={changer.mutateAsync}>
      <p className="text-small text-texte-2">
        Le nouveau prix s&apos;applique à la période qui commence après le{" "}
        {formatDate(abonnement.current_period_end)}. Les modules de la nouvelle
        offre remplacent dès maintenant ceux de l&apos;abonnement.
      </p>
      <ChampRecherche
        nom="plan_id"
        libelle="Nouvelle offre"
        options={(offres.data?.items ?? []).filter(
          (offre) => offre.active && offre.id !== abonnement.plan.id,
        )}
        cleDe={(offre) => offre.id}
        libelleDe={(offre) => offre.name}
        detailDe={formatPrix}
      />
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        aide="Inscrit au journal de l'établissement."
      />
      <ActionsFormulaire libelle="Changer d'offre" surAnnulation={surFin} />
    </Formulaire>
  );
}

const schemaModules = z.object({
  modules: z.array(z.string()),
  reason: motifRequis,
});

function FormulaireModules({
  abonnement,
  surFin,
}: {
  abonnement: Abonnement;
  surFin: () => void;
}) {
  const offres = useLecture<OffresEtModules>("/platform/plans");
  const formulaire = useFormulaire({
    schema: schemaModules,
    valeurs: { modules: abonnement.modules, reason: "" },
  });
  const definir = useEcriture<z.output<typeof schemaModules>, Abonnement>({
    methode: "PUT",
    chemin: `${CHEMIN_ABONNEMENTS}/${abonnement.id}/modules`,
    corps: (saisie) => ({ ...saisie, version: abonnement.version }),
    invalide: INVALIDE,
    succes: "Modules enregistrés.",
    apresSucces: surFin,
  });
  return (
    <EtatLecture lecture={offres}>
      {({ modules }) => (
        <Formulaire formulaire={formulaire} surEnvoi={definir.mutateAsync}>
          <p className="text-small text-texte-2">
            Un module retiré se ferme aussitôt pour cet établissement ; ses
            données sont conservées. L&apos;offre ne change pas.
          </p>
          <Champ nom="modules" libelle="Modules ouverts">
            {({ value, onChange }) => (
              <ChoixModules
                catalogue={modules}
                choisis={value as unknown as string[]}
                surChangement={onChange}
              />
            )}
          </Champ>
          <ChampZoneTexte
            nom="reason"
            libelle="Motif"
            lignes={3}
            aide="Inscrit au journal de l'établissement."
          />
          <ActionsFormulaire
            libelle="Enregistrer les modules"
            surAnnulation={surFin}
          />
        </Formulaire>
      )}
    </EtatLecture>
  );
}

const TITRES: Record<"plan" | "modules", string> = {
  plan: "Changer d'offre",
  modules: "Modifier les modules",
};

function precisionEvenement(evenement: EvenementAbonnement): string {
  const { type, details, reason } = evenement;
  const texte = (cle: string) =>
    typeof details[cle] === "string" ? (details[cle] as string) : "";
  const precision =
    type === "plan_changed"
      ? `${texte("from_plan")} → ${texte("to_plan")}`
      : type === "renewed"
        ? `Du ${formatDate(texte("period_start"))} au ${formatDate(texte("period_end"))}`
        : type === "past_due"
          ? `Grâce jusqu'au ${formatDate(texte("grace_until"))}`
          : "";
  return [precision, reason].filter(Boolean).join(". ") || "—";
}

/** Ce qui demande une décision, dit en tête de fiche. */
function AlerteAbonnement({ abonnement }: { abonnement: Abonnement }) {
  if (abonnement.status === "past_due" && abonnement.grace_until) {
    return (
      <Alerte
        ton="attention"
        titre={`${pluriel(abonnement.overdue_invoices, "facture en retard", "factures en retard")}. Suspension après le ${formatDate(abonnement.grace_until)} sans règlement.`}
      />
    );
  }
  if (abonnement.status === "suspended") {
    return (
      <Alerte
        ton="attention"
        titre={
          abonnement.suspension_cause === "unpaid"
            ? "Suspendu pour impayé : le règlement des factures en retard rétablit l'accès."
            : "Suspendu par décision de la plateforme : seule une réactivation rétablit l'accès."
        }
      />
    );
  }
  if (abonnement.cancellation_requested_at && !abonnement.ended_at) {
    return (
      <Alerte
        titre={`Résiliation programmée pour le ${formatDate(abonnement.current_period_end)}.`}
      >
        {abonnement.cancellation_reason}
      </Alerte>
    );
  }
  return null;
}

function Contenu({ abonnement }: { abonnement: Abonnement }) {
  const { peut } = usePermissions();
  const [panneau, setPanneau] = React.useState<Panneau | null>(null);
  const catalogue = useLecture<OffresEtModules>("/platform/plans").data?.modules;
  const fermer = () => setPanneau(null);
  const { status } = abonnement;
  const { libelle, ton, icone } = STATUTS_ABONNEMENT[status];
  const enCours = !abonnement.ended_at;
  const gerer = peut("saas.subscription.manage") && enCours;
  const principale: Decision | null =
    status === "trial"
      ? "activate"
      : status === "suspended"
        ? "reactivate"
        : null;
  return (
    <>
      <EntetePage
        titre={abonnement.tenant.name}
        contexte={[
          abonnement.plan.name,
          formatPrix(abonnement),
          ton && icone ? (
            <StatusBadge key="statut" tone={ton} icon={icone}>
              {libelle}
            </StatusBadge>
          ) : (
            libelle
          ),
        ]}
        actions={
          gerer ? (
            <>
              {principale ? (
                <Button onClick={() => setPanneau(principale)}>
                  {DECISIONS[principale].bouton}
                </Button>
              ) : null}
              <MenuActions
                contour
                libelle="Autres actions sur l'abonnement"
                actions={[
                  {
                    libelle: "Changer d'offre",
                    icone: RefreshCw,
                    surChoix: () => setPanneau("plan"),
                  },
                  {
                    libelle: "Modifier les modules",
                    icone: Blocks,
                    surChoix: () => setPanneau("modules"),
                  },
                  status !== "suspended" &&
                    abonnement.cancellation_requested_at !== null && {
                      libelle: "Annuler la résiliation",
                      icone: Undo2,
                      surChoix: () => setPanneau("resume"),
                    },
                  status !== "suspended" && {
                    libelle: "Suspendre",
                    icone: status === "active" ? CirclePause : CirclePlay,
                    destructive: true,
                    surChoix: () => setPanneau("suspend"),
                  },
                  (abonnement.cancellation_requested_at === null ||
                    status === "suspended") && {
                    libelle: "Résilier",
                    icone: X,
                    destructive: true,
                    surChoix: () => setPanneau("cancel"),
                  },
                ]}
              />
            </>
          ) : null
        }
      />
      <AlerteAbonnement abonnement={abonnement} />
      <SectionPage titre="Conditions">
        <ListeDefinitions
          elements={[
            { libelle: "Début", valeur: formatDate(abonnement.start_date) },
            {
              libelle: status === "trial" ? "Période d'essai" : "Période en cours",
              valeur: `Du ${formatDate(abonnement.current_period_start)} au ${formatDate(abonnement.current_period_end)}`,
            },
            {
              libelle: "À l'échéance",
              valeur: abonnement.ended_at
                ? `Terminé le ${formatDate(abonnement.ended_at)}`
                : abonnement.cancellation_requested_at || !abonnement.auto_renew
                  ? "S'arrête"
                  : status === "trial"
                    ? "S'arrête si l'essai n'est pas converti"
                    : "Se renouvelle",
            },
            {
              libelle: "Élèves inscrits",
              valeur: (
                <>
                  <EffectifAbonnement abonnement={abonnement} />
                  {abonnement.student_count_at ? (
                    <span className="text-texte-2">
                      {" "}
                      (compté le {formatDate(abonnement.student_count_at)})
                    </span>
                  ) : null}
                </>
              ),
            },
            {
              libelle: "Statut de l'établissement",
              valeur:
                abonnement.tenant.status === "active"
                  ? "Actif"
                  : abonnement.tenant.status === "suspended"
                    ? "Suspendu"
                    : abonnement.tenant.status === "archived"
                      ? "Archivé"
                      : "En configuration",
            },
            {
              libelle: "Modules ouverts",
              valeur: catalogue
                ? catalogue
                    .filter((module) => abonnement.modules.includes(module.code))
                    .map((module) => module.name)
                    .join(", ")
                : "…",
            },
          ]}
        />
      </SectionPage>
      <SectionPage titre="Historique">
        <Tableau
          legende="Historique de l'abonnement"
          lignes={abonnement.events ?? []}
          cle={(evenement) => evenement.id}
          colonnes={[
            {
              cle: "type",
              titre: "Changement",
              rendu: (evenement) => libelleEvenement(evenement.type),
            },
            {
              cle: "precision",
              titre: "Précision",
              rendu: precisionEvenement,
            },
            {
              cle: "auteur",
              titre: "Origine",
              secondaire: true,
              rendu: (evenement) =>
                evenement.automatic ? "Échéance automatique" : "Plateforme",
            },
            {
              cle: "date",
              titre: "Date",
              mobile: "valeur",
              rendu: (evenement) => formatDateHeure(evenement.created_at),
            },
          ]}
        />
      </SectionPage>
      <Sheet open={panneau !== null} onOpenChange={(v) => !v && fermer()}>
        <SheetContent
          titre={
            panneau === "plan" || panneau === "modules"
              ? TITRES[panneau]
              : panneau
                ? DECISIONS[panneau].titre
                : ""
          }
          description={abonnement.tenant.name}
        >
          {panneau === "plan" ? (
            <FormulaireChangementOffre abonnement={abonnement} surFin={fermer} />
          ) : panneau === "modules" ? (
            <FormulaireModules abonnement={abonnement} surFin={fermer} />
          ) : panneau ? (
            <FormulaireDecision
              abonnement={abonnement}
              decision={panneau}
              surFin={fermer}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </>
  );
}

export function FicheAbonnement({ id }: { id: string }) {
  const lecture = useLecture<Abonnement>(`${CHEMIN_ABONNEMENTS}/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="Abonnement" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="L'abonnement n'a pas pu être chargé."
      >
        {(abonnement) => <Contenu abonnement={abonnement} />}
      </EtatLecture>
    </CorpsPage>
  );
}
