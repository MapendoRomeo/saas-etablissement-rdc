"use client";

/** Remboursements : demande, décision par une autre personne, versement. */

import * as React from "react";
import Link from "next/link";
import { FileDown } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampMontant,
  ChampZoneTexte,
  Formulaire,
  montantRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { ListeDefinitions } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { ErreurApi, useEcriture } from "@/lib/api/requetes";
import {
  enSaisie,
  formatDate,
  formatDateHeure,
  formatMontant,
} from "@/lib/format";
import { usePermissions, useSession } from "@/lib/session";
import { EtatRemboursement } from "@/features/cash/affichage";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { DialogueMotif } from "@/features/cash/motif";
import type { PaiementDetaille, Remboursement } from "@/features/cash/types";
import {
  FormulaireVersement,
  type SaisieVersement,
} from "@/features/cash/versement";
import { BoutonPdf } from "@/features/finance/bouton-pdf";

type Action = { type: "voir" | "refuser" | "verser"; cible: Remboursement };

export function ListeRemboursements() {
  const liste = useListe<Remboursement>("/finance/refunds", {
    filtres: ["status"],
  });
  const [action, setAction] = React.useState<Action | null>(null);
  const fermer = () => setAction(null);
  return (
    <>
      <TableauListe
        liste={liste}
        legende="Remboursements"
        entite={{ singulier: "remboursement", pluriel: "remboursements" }}
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: [
              { valeur: "requested", libelle: "À approuver" },
              { valeur: "approved", libelle: "À verser" },
              { valeur: "paid", libelle: "Versés" },
              { valeur: "rejected", libelle: "Refusés" },
            ],
          },
        ]}
        cle={(r) => r.id}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            rendu: (r) => (
              <button
                type="button"
                onClick={() => setAction({ type: "voir", cible: r })}
                className="text-left font-medium hover:underline"
              >
                {r.student.display_name}
              </button>
            ),
          },
          { cle: "number", titre: "Numéro", rendu: (r) => r.number, className: "font-mono" },
          {
            cle: "payment",
            titre: "Paiement",
            secondaire: true,
            mobile: "masquee",
            rendu: (r) => (
              <Link
                href={`/finances/paiements/${r.payment.id}`}
                className="text-action hover:underline"
              >
                {r.payment.number}
              </Link>
            ),
          },
          {
            cle: "created_at",
            titre: "Demandé le",
            triable: true,
            mobile: "precision",
            rendu: (r) => formatDate(r.created_at),
          },
          {
            cle: "status",
            titre: "Statut",
            mobile: "valeur",
            rendu: (r) => <EtatRemboursement statut={r.status} />,
          },
          {
            cle: "amount_minor",
            titre: "Montant",
            triable: true,
            alignement: "droite",
            mobile: "valeur",
            rendu: (r) => formatMontant(r.amount_minor, r.currency),
          },
        ]}
        actions={(r) => (
          <MenuActions
            libelle={`Actions pour ${r.number}`}
            actions={[
              {
                libelle: "Voir la demande",
                surChoix: () => setAction({ type: "voir", cible: r }),
              },
            ]}
          />
        )}
        vide={
          <EmptyState
            title="Aucun remboursement n'a été demandé."
            description="Une demande se fait depuis la fiche d'un paiement."
          />
        }
      />
      <Sheet
        open={action?.type === "voir"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {action ? (
          <SheetContent
            titre={`Remboursement ${action.cible.number}`}
            description={action.cible.student.display_name}
          >
            <FicheRemboursement
              remboursement={action.cible}
              surFin={fermer}
              surChoix={(type) => setAction({ type, cible: action.cible })}
            />
          </SheetContent>
        ) : null}
      </Sheet>
      {action?.type === "refuser" ? (
        <RefusRemboursement cible={action.cible} surFin={fermer} />
      ) : null}
      <Sheet
        open={action?.type === "verser"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {action ? (
          <SheetContent
            titre="Verser le remboursement"
            description={`${formatMontant(action.cible.amount_minor, action.cible.currency)} à remettre pour ${action.cible.student.display_name}`}
          >
            <Versement
              cible={action.cible}
              surFin={fermer}
              // Versé, il a son reçu : la fiche le propose aussitôt.
              surVersement={(verse) => setAction({ type: "voir", cible: verse })}
            />
          </SheetContent>
        ) : null}
      </Sheet>
    </>
  );
}

function FicheRemboursement({
  remboursement: r,
  surFin,
  surChoix,
}: {
  remboursement: Remboursement;
  surFin: () => void;
  surChoix: (type: "refuser" | "verser") => void;
}) {
  const { peut } = usePermissions();
  const { user } = useSession();
  const auteur = r.requested_by?.user_id === user.id;
  const { executer, dialogue } = useConfirmationIdentite("refund.approve");
  const approuver = useEcriture<void, Remboursement>({
    chemin: `/finance/refunds/${r.id}/approve`,
    corps: () => ({}),
    invalide: ["/finance"],
    succes: "Remboursement approuvé.",
    apresSucces: surFin,
  });
  const gestion = peut("payment.refund");
  const [echec, setEchec] = React.useState<string | null>(null);
  async function decider() {
    setEchec(null);
    try {
      await executer(() => approuver.mutateAsync());
    } catch (erreur) {
      if (!(erreur instanceof ErreurApi)) throw erreur;
      setEchec(erreur.message);
    }
  }
  return (
    <div className="flex flex-col gap-6">
      <ListeDefinitions
        elements={[
          { libelle: "Statut", valeur: <EtatRemboursement statut={r.status} /> },
          { libelle: "Montant", valeur: formatMontant(r.amount_minor, r.currency) },
          ...(r.currency !== r.base_currency
            ? [
                {
                  libelle: "Équivalent d'origine",
                  valeur: formatMontant(r.base_amount_minor, r.base_currency),
                },
              ]
            : []),
          {
            libelle: "Paiement",
            valeur: (
              <Link
                href={`/finances/paiements/${r.payment.id}`}
                className="text-action hover:underline"
              >
                {r.payment.number},{" "}
                {formatMontant(r.payment.amount_minor, r.payment.currency)}
              </Link>
            ),
          },
          { libelle: "Motif", valeur: r.reason },
          {
            libelle: "Demandé par",
            valeur: `${r.requested_by?.label ?? "—"}, le ${formatDateHeure(r.created_at)}`,
          },
          ...(r.decided_at
            ? [
                {
                  libelle: "Décision",
                  valeur: `${r.decided_by?.label ?? "—"}, le ${formatDateHeure(r.decided_at)}`,
                },
              ]
            : []),
          ...(r.decision_note
            ? [{ libelle: "Motif du refus", valeur: r.decision_note }]
            : []),
          ...(r.paid_at
            ? [
                {
                  libelle: "Versé",
                  valeur: `${r.method?.name ?? ""} ${r.reference ?? r.cash_register?.name ?? ""}, le ${formatDateHeure(r.paid_at)}`,
                },
                ...(r.beneficiary_name || r.payer_name
                  ? [
                      {
                        libelle: "Remis à",
                        valeur: r.beneficiary_name ?? r.payer_name,
                      },
                    ]
                  : []),
              ]
            : []),
        ]}
      />
      {r.status === "paid" ? (
        <BoutonPdf
          chemin={`/finance/refunds/${r.id}/pdf`}
          nom={`recu-${r.number}.pdf`}
          echec="Le reçu n'a pas pu être téléchargé."
          loadingText="Préparation…"
          className="self-start"
        >
          <FileDown aria-hidden="true" className="size-4.5" />
          Télécharger le reçu
        </BoutonPdf>
      ) : null}
      {gestion && r.status === "requested" && auteur ? (
        <Alerte titre="Une autre personne doit décider cette demande.">
          Vous en êtes l&apos;auteur.
        </Alerte>
      ) : null}
      {echec ? <Alerte ton="danger" titre={echec} /> : null}
      {gestion ? (
        <div className="flex flex-wrap justify-end gap-2">
          {(r.status === "requested" || r.status === "approved") && !auteur ? (
            <Button variant="danger" onClick={() => surChoix("refuser")}>
              Refuser
            </Button>
          ) : null}
          {r.status === "requested" && !auteur ? (
            <Button
              loading={approuver.isPending}
              loadingText="Approbation…"
              onClick={() => void decider()}
            >
              Approuver {formatMontant(r.amount_minor, r.currency)}
            </Button>
          ) : null}
          {r.status === "approved" ? (
            <Button onClick={() => surChoix("verser")}>Verser</Button>
          ) : null}
        </div>
      ) : null}
      {dialogue}
    </div>
  );
}

function RefusRemboursement({
  cible,
  surFin,
}: {
  cible: Remboursement;
  surFin: () => void;
}) {
  const refuser = useEcriture<{ note: string }, Remboursement>({
    chemin: `/finance/refunds/${cible.id}/reject`,
    invalide: ["/finance"],
    succes: "Remboursement refusé.",
    apresSucces: surFin,
  });
  return (
    <DialogueMotif
      ouvert
      surFermeture={surFin}
      titre="Refuser le remboursement"
      description={`${cible.number}, ${formatMontant(cible.amount_minor, cible.currency)}. Le demandeur sera prévenu.`}
      action="Refuser le remboursement"
      actionEnCours="Refus…"
      destructif
      surEnvoi={(note) => refuser.mutateAsync({ note })}
    />
  );
}

function Versement({
  cible,
  surFin,
  surVersement,
}: {
  cible: Remboursement;
  surFin: () => void;
  surVersement: (verse: Remboursement) => void;
}) {
  const { executer, dialogue } = useConfirmationIdentite("refund.pay");
  const verser = useEcriture<SaisieVersement, Remboursement>({
    chemin: `/finance/refunds/${cible.id}/pay`,
    idempotente: true,
    invalide: ["/finance"],
    succes: "Remboursement versé.",
    apresSucces: surVersement,
  });
  return (
    <>
      <FormulaireVersement
        devise={cible.currency}
        beneficiaire={cible.payer_name ?? ""}
        libelle={`Verser ${formatMontant(cible.amount_minor, cible.currency)}`}
        surEnvoi={(saisie) => executer(() => verser.mutateAsync(saisie))}
        surAnnulation={surFin}
      />
      {dialogue}
    </>
  );
}

/** Demande depuis la fiche d'un paiement. */
export function DemandeRemboursement({
  paiement,
  surFin,
}: {
  paiement: PaiementDetaille;
  surFin: () => void;
}) {
  const plafond = paiement.refundable_minor;
  const schema = z.object({
    amount_minor: montantRequis(paiement.currency).refine(
      (montant) => montant <= plafond,
      `Le montant remboursable est de ${formatMontant(plafond, paiement.currency)}.`,
    ),
    reason: texteRequis("Indiquez le motif du remboursement.", 500).min(
      5,
      "Expliquez en quelques mots (5 caractères au moins).",
    ),
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: { amount_minor: enSaisie(plafond, paiement.currency), reason: "" },
  });
  const demander = useEcriture<z.output<typeof schema>, Remboursement>({
    chemin: "/finance/refunds",
    corps: (saisie) => ({ payment_id: paiement.id, ...saisie }),
    idempotente: true,
    invalide: ["/finance"],
    succes: "Demande envoyée. Une autre personne doit l'approuver.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={demander.mutateAsync}>
      <ChampMontant
        nom="amount_minor"
        libelle="Montant à rembourser"
        devise={paiement.currency}
        aide={`Au plus ${formatMontant(plafond, paiement.currency)}.`}
        className="w-60"
      />
      <ChampZoneTexte nom="reason" libelle="Motif" lignes={3} maxLength={500} />
      <p className="text-small text-texte-2">
        Le montant est d&apos;abord repris sur le crédit éventuel, puis sur les
        dernières factures réglées, qui redeviennent dues.
      </p>
      <ActionsFormulaire
        libelle="Demander le remboursement"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}
