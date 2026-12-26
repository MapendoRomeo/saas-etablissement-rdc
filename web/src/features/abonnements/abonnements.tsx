"use client";

/** Abonnements des établissements (UX-PLT-05) : liste, alertes, souscription. */

import * as React from "react";
import { CalendarClock, Plus } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampInterrupteur,
  ChampRecherche,
  ChampSegmente,
  Formulaire,
  choixRequis,
  dateRequise,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { EchecEcriture } from "@/features/abonnements/echec-ecriture";
import {
  STATUTS_ABONNEMENT,
  formatPrix,
  pluriel,
  type Abonnement,
  type BilanEcheances,
  type EtablissementResume,
  type OffresEtModules,
  type SyntheseAbonnements,
} from "@/features/abonnements/types";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import { aujourdhui, formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

export const CHEMIN_ABONNEMENTS = "/platform/subscriptions";
const CHEMIN_SANS_ABONNEMENT = `${CHEMIN_ABONNEMENTS}/unsubscribed`;

/** Phrase de retour du traitement des échéances ; nomme aussi les échecs. */
export function resumerBilan(bilan: BilanEcheances): string {
  const faits = [
    bilan.invoices_issued > 0 &&
      pluriel(bilan.invoices_issued, "facture émise", "factures émises"),
    bilan.past_due > 0 &&
      pluriel(bilan.past_due, "abonnement en retard", "abonnements en retard"),
    bilan.suspended > 0 && pluriel(bilan.suspended, "suspension", "suspensions"),
    bilan.ended > 0 &&
      pluriel(bilan.ended, "abonnement terminé", "abonnements terminés"),
    bilan.regularized > 0 &&
      pluriel(bilan.regularized, "régularisation", "régularisations"),
    bilan.reminded > 0 && pluriel(bilan.reminded, "rappel envoyé", "rappels envoyés"),
    bilan.failed > 0 &&
      `${pluriel(bilan.failed, "abonnement non traité", "abonnements non traités")}, à relancer`,
  ].filter(Boolean);
  const traites = pluriel(
    bilan.processed,
    "abonnement vérifié",
    "abonnements vérifiés",
  );
  return faits.length > 0
    ? `${traites} : ${faits.join(", ")}.`
    : `${traites}, rien à changer.`;
}

/**
 * Applique les échéances du jour, comme le fait le worker chaque heure. Le
 * bouton va dans l'en-tête, l'échec éventuel dans la page.
 */
export function useEcheances() {
  const traiter = useEcriture<void, BilanEcheances>({
    chemin: `${CHEMIN_ABONNEMENTS}/run-due`,
    corps: () => undefined,
    invalide: [CHEMIN_ABONNEMENTS, "/platform/invoices"],
    succes: resumerBilan,
  });
  return {
    bouton: (
      <Button
        variant="secondary"
        loading={traiter.isPending}
        loadingText="Traitement…"
        onClick={() => traiter.mutate()}
      >
        <CalendarClock aria-hidden="true" className="size-4.5" />
        Appliquer les échéances
      </Button>
    ),
    echec: <EchecEcriture erreur={traiter.error} />,
  };
}

const schemaSouscription = z.object({
  tenant_id: choixRequis("Choisissez l'établissement."),
  plan_id: choixRequis("Choisissez l'offre."),
  depart: choixRequis("Choisissez comment commencer."),
  start_date: dateRequise("Indiquez la date de début."),
  auto_renew: z.boolean(),
});

export function FormulaireSouscription({
  ecole,
  surFin,
}: {
  /** Déjà connue depuis sa fiche : elle ne se choisit pas. */
  ecole?: Pick<EtablissementResume, "id" | "name">;
  surFin: () => void;
}) {
  // Un seul suffit pour savoir s'il en reste ; le choix se fait par recherche.
  const etablissements = useLecture<PageApi<EtablissementResume>>(
    CHEMIN_SANS_ABONNEMENT,
    { parametres: { page_size: 1 } },
  );
  const offres = useLecture<OffresEtModules>("/platform/plans");
  const formulaire = useFormulaire({
    schema: schemaSouscription,
    valeurs: {
      tenant_id: ecole?.id ?? "",
      plan_id: "",
      depart: "",
      start_date: aujourdhui(),
      auto_renew: true,
    },
  });
  const souscrire = useEcriture<z.output<typeof schemaSouscription>, Abonnement>({
    chemin: CHEMIN_ABONNEMENTS,
    corps: ({ depart, ...saisie }) => ({ ...saisie, trial: depart === "essai" }),
    invalide: [
      CHEMIN_ABONNEMENTS,
      "/platform/invoices",
      "/platform/plans",
      "/platform/tenants",
      "/platform/overview",
    ],
    succes: (abonnement) => `${abonnement.tenant.name} est abonné.`,
    apresSucces: surFin,
  });
  const planId = useWatch({ control: formulaire.control, name: "plan_id" });
  const choisie = offres.data?.items.find((offre) => offre.id === planId);
  return (
    <EtatLecture
      lecture={etablissements}
      titreErreur="Les établissements n'ont pas pu être chargés."
      estVide={({ total }) => total === 0}
      vide={
        <EmptyState title="Tous les établissements ont déjà un abonnement." />
      }
    >
      {() => (
        <Formulaire formulaire={formulaire} surEnvoi={souscrire.mutateAsync}>
          {ecole ? null : (
            <ChampRecherche<EtablissementResume>
              nom="tenant_id"
              libelle="Établissement"
              chemin={CHEMIN_SANS_ABONNEMENT}
              cleDe={(item) => item.id}
              libelleDe={(item) => item.name}
              detailDe={(item) => item.code}
            />
          )}
          <ChampRecherche
            nom="plan_id"
            libelle="Offre"
            options={(offres.data?.items ?? []).filter((offre) => offre.active)}
            cleDe={(offre) => offre.id}
            libelleDe={(offre) => offre.name}
            detailDe={formatPrix}
          />
          <ChampSegmente
            nom="depart"
            libelle="Commencer par"
            aide={
              choisie
                ? choisie.trial_days > 0
                  ? `Essai de ${choisie.trial_days} jours sans facture, ou première facture dès maintenant.`
                  : "Cette offre ne prévoit pas d'essai."
                : undefined
            }
            segments={[
              { valeur: "essai", libelle: "Un essai" },
              { valeur: "facture", libelle: "La période payante" },
            ]}
          />
          <ChampDate
            nom="start_date"
            libelle="Début"
            max={aujourdhui()}
            aide="Une date passée reprend un contrat en cours, sans facturer les périodes écoulées."
          />
          <ChampInterrupteur
            nom="auto_renew"
            libelle="Renouveler à chaque période"
            aide="Sinon, l'abonnement s'arrête à la fin de la période."
          />
          <ActionsFormulaire
            libelle="Abonner l'établissement"
            surAnnulation={surFin}
          />
        </Formulaire>
      )}
    </EtatLecture>
  );
}

export function StatutAbonnementLigne({ abonnement }: { abonnement: Abonnement }) {
  const { libelle, ton, icone } = STATUTS_ABONNEMENT[abonnement.status];
  return (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

function contexteSynthese(synthese: SyntheseAbonnements | undefined) {
  if (!synthese) return undefined;
  return [
    pluriel(synthese.open, "abonnement en cours", "abonnements en cours"),
    synthese.due_soon > 0 &&
      pluriel(synthese.due_soon, "échéance proche", "échéances proches"),
    synthese.past_due > 0 && `${synthese.past_due} en retard`,
    synthese.suspended > 0 &&
      pluriel(synthese.suspended, "suspendu", "suspendus"),
    synthese.without_subscription > 0 &&
      pluriel(
        synthese.without_subscription,
        "établissement sans abonnement",
        "établissements sans abonnement",
      ),
  ].filter(Boolean);
}

export function EcranAbonnements() {
  const { peut } = usePermissions();
  const [ouvert, setOuvert] = React.useState(false);
  const echeances = useEcheances();
  const liste = useListe<Abonnement>(CHEMIN_ABONNEMENTS, {
    filtres: ["status", "alert"],
  });
  const synthese = (
    liste.lecture.data as
      | (PageApi<Abonnement> & { summary: SyntheseAbonnements })
      | undefined
  )?.summary;
  const gerer = peut("saas.subscription.manage");
  const abonner = gerer ? (
    <Button onClick={() => setOuvert(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Abonner un établissement
    </Button>
  ) : null;
  return (
    <CorpsPage>
      <EntetePage
        titre="Abonnements"
        contexte={contexteSynthese(synthese)}
        actions={
          gerer && synthese && synthese.open > 0 ? (
            // Au téléphone, le second bouton passe à la ligne.
            <div className="flex max-w-[calc(100vw-2rem)] flex-wrap items-center gap-2">
              {echeances.bouton}
              {abonner}
            </div>
          ) : null
        }
      />
      {echeances.echec}
      <TableauListe
        liste={liste}
        legende="Abonnements des établissements"
        entite={{ singulier: "abonnement", pluriel: "abonnements" }}
        recherche="Rechercher un établissement"
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: [
              ...Object.entries(STATUTS_ABONNEMENT).map(
                ([valeur, { libelle }]) => ({ valeur, libelle }),
              ),
              { valeur: "all", libelle: "Tous, même terminés" },
            ],
          },
          {
            cle: "alert",
            libelle: "Alerte",
            options: [{ valeur: "due_soon", libelle: "Échéance proche" }],
          },
        ]}
        cle={(abonnement) => abonnement.id}
        href={(abonnement) => `/plateforme/abonnements/${abonnement.id}`}
        colonnes={[
          {
            cle: "tenant",
            titre: "Établissement",
            triable: true,
            rendu: (a) => (
              <span className="flex items-center gap-3">
                <Initiales nom={a.tenant.name} />
                <span className="min-w-0">{a.tenant.name}</span>
              </span>
            ),
          },
          { cle: "plan", titre: "Offre", triable: true, rendu: (a) => a.plan.name },
          {
            cle: "price",
            titre: "Prix",
            alignement: "droite",
            secondaire: true,
            mobile: "masquee",
            rendu: formatPrix,
          },
          {
            cle: "students",
            titre: "Élèves",
            triable: true,
            alignement: "droite",
            secondaire: true,
            mobile: "masquee",
            rendu: (a) => <EffectifAbonnement abonnement={a} />,
          },
          {
            cle: "period_end",
            titre: "Échéance",
            triable: true,
            mobile: "precision",
            rendu: (a) => (
              <span className="whitespace-nowrap">
                {a.due_soon
                  ? `${formatDate(a.current_period_end)}, dans ${pluriel(a.days_left, "jour", "jours")}`
                  : formatDate(a.current_period_end)}
              </span>
            ),
          },
          {
            cle: "status",
            titre: "Statut",
            mobile: "valeur",
            rendu: (a) => <StatutAbonnementLigne abonnement={a} />,
          },
        ]}
        vide={
          <EmptyState
            title="Aucun établissement n'est encore abonné."
            description="Créez d'abord une offre, puis abonnez un établissement."
            action={abonner}
          />
        }
      />
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Abonner un établissement">
          <FormulaireSouscription surFin={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}

/** « 280 sur 300 » ; le dépassement du plafond est signalé en toutes lettres. */
export function EffectifAbonnement({
  abonnement,
}: {
  abonnement: Pick<Abonnement, "student_count" | "max_students">;
}) {
  const { student_count: effectif, max_students: plafond } = abonnement;
  if (effectif === null) return "—";
  if (plafond === null) return effectif;
  return effectif > plafond ? (
    <span className="font-medium text-alerte">
      {effectif} sur {plafond}, dépassé
    </span>
  ) : (
    `${effectif} sur ${plafond}`
  );
}
