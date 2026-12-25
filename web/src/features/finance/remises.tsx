"use client";

/**
 * Remises et exonérations (US-13-06) : une personne demande, une autre décide.
 * Une remise approuvée se déduit des factures créées ensuite.
 */

import * as React from "react";
import { Clock3, Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampRecherche,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  choixOptionnel,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  enUniteMineure,
  formatDate,
  formatMontant,
  parseLocalizedNumber,
  type Currency,
} from "@/lib/format";
import { useAnnee, usePermissions, useSession } from "@/lib/session";
import { valeurRemise } from "@/features/finance/affichage";
import type { EleveRef, Frais, Remise } from "@/features/finance/types";

const CHEMIN = "/finance/discounts";
const STATUTS: Record<Remise["status"], string> = {
  pending: "À décider",
  approved: "Approuvée",
  rejected: "Refusée",
};

const schema = z
  .object({
    student_id: choixRequis("Choisissez l'élève concerné."),
    fee_id: choixOptionnel(),
    discount_type: z.enum(["percentage", "fixed"]),
    percentage: z.string(),
    amount_minor: z.string(),
    currency: z.enum(["USD", "CDF"]),
    reason: z
      .string()
      .trim()
      .min(5, "Expliquez la remise en quelques mots.")
      .max(500, "500 caractères au maximum."),
  })
  .superRefine((valeurs, contexte) => {
    if (valeurs.discount_type === "percentage") {
      const taux = parseLocalizedNumber(valeurs.percentage);
      if (taux === null || taux <= 0 || taux > 100) {
        contexte.addIssue({
          code: "custom",
          path: ["percentage"],
          message: "Indiquez un pourcentage entre 0,01 et 100.",
        });
      }
    } else if (!enUniteMineure(valeurs.amount_minor, valeurs.currency)) {
      contexte.addIssue({
        code: "custom",
        path: ["amount_minor"],
        message: "Indiquez un montant valide dans cette devise.",
      });
    }
  });

type Saisie = z.output<typeof schema>;

function FormulaireRemise({
  anneeId,
  surFin,
}: {
  anneeId: string;
  surFin: () => void;
}) {
  const frais = useLecture<{ items: Frais[] }>("/finance/fees", {
    parametres: { year_id: anneeId, active: true },
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      student_id: "",
      fee_id: "",
      discount_type: "percentage",
      percentage: "",
      amount_minor: "",
      currency: "USD",
      reason: "",
    },
  });
  const demander = useEcriture<Saisie, Remise>({
    chemin: CHEMIN,
    corps: (saisie) => ({
      year_id: anneeId,
      student_id: saisie.student_id,
      fee_id: saisie.fee_id,
      discount_type: saisie.discount_type,
      reason: saisie.reason,
      ...(saisie.discount_type === "percentage"
        ? { percentage: saisie.percentage.replace(/\s/g, "").replace(",", ".") }
        : {
            amount_minor: enUniteMineure(saisie.amount_minor, saisie.currency),
            currency: saisie.currency,
          }),
    }),
    invalide: [CHEMIN, "/finance/balances"],
    succes: "Demande envoyée. Une autre personne doit la décider.",
    apresSucces: surFin,
  });
  const [type, fraisId] = formulaire.watch(["discount_type", "fee_id"]);
  // Un montant fixe suit la devise du frais visé.
  const visee = frais.data?.items.find((f) => f.id === fraisId)?.currency;
  React.useEffect(() => {
    if (visee) formulaire.setValue("currency", visee);
  }, [visee, formulaire]);

  return (
    <Formulaire formulaire={formulaire} surEnvoi={demander.mutateAsync}>
      <ChampRecherche<EleveRef>
        nom="student_id"
        libelle="Élève"
        chemin="/students"
        cleDe={(eleve) => eleve.id}
        libelleDe={(eleve) => eleve.display_name}
        detailDe={(eleve) => eleve.matricule}
      />
      <ChampChoix
        nom="fee_id"
        libelle="Frais concerné"
        facultatif
        invite="Tous les frais de l'année"
        optionVide="Tous les frais de l'année"
        options={(frais.data?.items ?? []).map((f) => ({
          valeur: f.id,
          libelle: `${f.name} (${formatMontant(f.amount_minor, f.currency)})`,
        }))}
      />
      <ChampSegmente
        nom="discount_type"
        libelle="Forme de la remise"
        segments={[
          { valeur: "percentage", libelle: "Pourcentage" },
          { valeur: "fixed", libelle: "Montant fixe" },
        ]}
      />
      {type === "percentage" ? (
        <ChampTexte
          nom="percentage"
          libelle="Pourcentage"
          inputMode="decimal"
          aide="100 pour une exonération totale."
        />
      ) : (
        <RangeeChamps>
          <ChampTexte
            nom="amount_minor"
            libelle="Montant pour l'année"
            inputMode="decimal"
          />
          <ChampChoix
            nom="currency"
            libelle="Devise"
            desactive={visee !== undefined}
            options={(["USD", "CDF"] satisfies Currency[]).map((devise) => ({
              valeur: devise,
              libelle: devise,
            }))}
          />
        </RangeeChamps>
      )}
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        maxLength={500}
        aide="La famille de l'élève pourra le lire."
      />
      <ActionsFormulaire
        libelle="Demander la remise"
        libelleEnCours="Envoi…"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function detailApplication(remise: Remise): string | null {
  if (remise.status !== "approved") return null;
  const deduit = remise.applied
    .map((a) => formatMontant(a.amount_minor, a.currency))
    .join(" et ");
  if (remise.discount_type === "percentage") {
    return deduit ? `${deduit} déduits` : "Pas encore déduite";
  }
  return `Reste ${formatMontant(remise.remaining_minor ?? 0, remise.currency ?? "USD")}`;
}

type Decision = { remise: Remise; accord: boolean };

export function EcranRemises() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const moi = useSession().user.id;
  const gerer = peut("fee.manage") && !lectureSeule && annee !== null;
  const [demande, setDemande] = React.useState(false);
  const [decision, setDecision] = React.useState<Decision | null>(null);
  const liste = useListe<Remise>(annee ? CHEMIN : null, {
    filtres: ["status"],
    parametres: { year_id: annee?.id },
  });
  const decider = useEcriture<Decision, Remise>({
    chemin: ({ remise, accord }) =>
      `${CHEMIN}/${remise.id}/${accord ? "approve" : "reject"}`,
    corps: () => ({}),
    invalide: [CHEMIN, "/finance/balances"],
    succes: (remise) =>
      remise.status === "approved" ? "Remise approuvée." : "Remise refusée.",
    apresSucces: () => setDecision(null),
  });
  const ouvrir = (remise: Remise, accord: boolean) => {
    decider.reset();
    setDecision({ remise, accord });
  };
  const ajouter = (variante: "primary" | "secondary") =>
    gerer ? (
      <Button variant={variante} onClick={() => setDemande(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Demander une remise
      </Button>
    ) : null;

  return (
    <CorpsPage>
      <EntetePage titre="Remises" precision={annee?.name} actions={ajouter("primary")} />
      <TableauListe
        liste={liste}
        legende="Remises et exonérations"
        entite={{ singulier: "remise", pluriel: "remises" }}
        recherche="Rechercher un élève"
        filtres={[
          {
            cle: "status",
            libelle: "État",
            options: Object.entries(STATUTS).map(([valeur, libelle]) => ({
              valeur,
              libelle,
            })),
          },
        ]}
        cle={(remise) => remise.id}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            rendu: (remise) => (
              <span className="flex items-center gap-3">
                <Initiales
                  nom={remise.student.display_name}
                  className="max-md:hidden"
                />
                <span className="flex min-w-0 flex-col">
                  <span className="font-semibold">
                    {remise.student.display_name}
                  </span>
                  <span className="text-caption font-normal text-texte-2">
                    {remise.class?.display_name ?? remise.student.matricule}
                  </span>
                </span>
              </span>
            ),
          },
          {
            cle: "value",
            titre: "Remise",
            alignement: "droite",
            mobile: "valeur",
            rendu: (remise) => (
              <span className="flex flex-col items-end">
                <span className="text-headline font-semibold">
                  {valeurRemise(remise)}
                </span>
                <span className="text-caption text-texte-2">
                  {detailApplication(remise)}
                </span>
              </span>
            ),
          },
          {
            cle: "fee",
            titre: "Frais concerné",
            rendu: (remise) => remise.fee?.name ?? "Tous les frais",
          },
          {
            cle: "reason",
            titre: "Motif",
            secondaire: true,
            className: "max-w-70 whitespace-normal",
            rendu: (remise) => remise.reason,
          },
          {
            cle: "requested_by",
            titre: "Demandée par",
            secondaire: true,
            mobile: "masquee",
            rendu: (remise) =>
              `${remise.requested_by?.label ?? "—"}, le ${formatDate(remise.created_at)}`,
          },
          {
            cle: "status",
            titre: "État",
            rendu: (remise) =>
              remise.status === "pending" ? (
                <span className="flex flex-col">
                  <Statut ton="warning" icone={Clock3}>
                    À décider
                  </Statut>
                  {gerer && remise.requested_by?.user_id === moi ? (
                    <span className="text-caption text-texte-2">
                      par une autre personne
                    </span>
                  ) : null}
                </span>
              ) : (
                <Statut>{STATUTS[remise.status]}</Statut>
              ),
          },
        ]}
        actions={
          gerer
            ? (remise) =>
                remise.status !== "pending" ||
                remise.requested_by?.user_id === moi ? null : (
                  <span className="inline-flex gap-1">
                    <Button
                      variant="secondary"
                      size="sm"
                      aria-label={`Approuver la remise de ${remise.student.display_name}`}
                      onClick={() => ouvrir(remise, true)}
                    >
                      Approuver
                    </Button>
                    <Button
                      variant="danger"
                      size="sm"
                      aria-label={`Refuser la remise de ${remise.student.display_name}`}
                      onClick={() => ouvrir(remise, false)}
                    >
                      Refuser
                    </Button>
                  </span>
                )
            : undefined
        }
        vide={
          <EmptyState
            title="Aucune remise pour cette année."
            description="Une remise approuvée se déduit des factures créées ensuite."
            action={ajouter("secondary")}
          />
        }
      />

      <Sheet open={demande} onOpenChange={setDemande}>
        <SheetContent
          titre="Demander une remise"
          description="Une autre personne devra l'approuver. Les factures déjà émises ne changent pas."
        >
          {annee ? (
            <FormulaireRemise
              anneeId={annee.id}
              surFin={() => setDemande(false)}
            />
          ) : null}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={decision !== null}
        onOpenChange={(ouvert) => !ouvert && setDecision(null)}
        title={
          decision?.accord ? "Approuver cette remise ?" : "Refuser cette remise ?"
        }
        description={
          decision ? (
            <>
              <p className="text-texte-1">
                {valeurRemise(decision.remise)} pour{" "}
                {decision.remise.student.display_name},{" "}
                {decision.remise.fee
                  ? `sur « ${decision.remise.fee.name} »`
                  : "sur tous les frais de l'année"}
                .
              </p>
              <p>Motif : {decision.remise.reason}</p>
              <p>
                {decision.accord
                  ? "Elle se déduira des prochaines factures de l'élève. Les factures déjà émises ne changent pas."
                  : "La demande sera close. Une nouvelle demande restera possible."}
              </p>
            </>
          ) : null
        }
        variant={decision?.accord ? "primary" : "destructive"}
        confirmLabel={
          decision?.accord ? "Approuver la remise" : "Refuser la remise"
        }
        loading={decider.isPending}
        loadingLabel="Enregistrement…"
        error={decider.error?.message}
        onConfirm={() => decision && decider.mutate(decision)}
      />
    </CorpsPage>
  );
}
