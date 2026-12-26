"use client";

/** Avances sur salaire : demande, accord d'une autre personne, annulation. */

import * as React from "react";
import {
  Ban,
  CircleCheck,
  Clock,
  FileText,
  HandCoins,
  Plus,
} from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampRecherche,
  ChampTexte,
  Formulaire,
  choixRequis,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  MontantPaie,
  STATUTS_AVANCE,
  texteMontant,
} from "@/features/paie/affichage";
import { DialogueMotif } from "@/features/cash/motif";
import {
  ChampPiece,
  PieceOuverte,
  pieceOptionnelle,
} from "@/features/paie/piece";
import { FeuilleRemboursement } from "@/features/paie/recuperation";
import type { Avance, EmployePaye, StatutAvance } from "@/features/paie/types";
import { useEcriture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enUniteMineure,
  formatDate,
  type Currency,
} from "@/lib/format";
import { SiPermission, usePermissions } from "@/lib/session";

const schemaAvance = z.object({
  employee_id: choixRequis("Choisissez l'employé."),
  amount: z.string().trim().min(1, "Indiquez le montant de l'avance."),
  installment: z.string(),
  request_date: dateRequise(),
  reason: texteRequis("Indiquez le motif.", 300),
  document_id: pieceOptionnelle(),
});

function FormulaireAvance({ surFermeture }: { surFermeture: () => void }) {
  const [employe, setEmploye] = React.useState<EmployePaye | null>(null);
  const devise: Currency = employe?.contract?.currency ?? "USD";
  const formulaire = useFormulaire({
    schema: schemaAvance,
    valeurs: {
      employee_id: "",
      amount: "",
      installment: "",
      request_date: aujourdhui(),
      reason: "",
      document_id: "",
    },
  });
  const demander = useEcriture<Record<string, unknown>, Avance>({
    chemin: "/payroll/advances",
    invalide: ["/payroll"],
    succes: "Avance enregistrée. Elle attend l'accord d'une autre personne.",
    apresSucces: surFermeture,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      correspondances={{
        amount_minor: "amount",
        installment_minor: "installment",
        currency: "amount",
      }}
      surEnvoi={async ({ amount, installment, ...saisie }) => {
        const montant = enUniteMineure(amount, devise);
        const part = installment.trim()
          ? enUniteMineure(installment, devise)
          : null;
        // La devise vient du contrat : le contrôle suit le choix de l'employé.
        if (!montant) {
          formulaire.setError("amount", {
            message: `Indiquez un montant valide en ${devise}.`,
          });
          return;
        }
        if (installment.trim() && !part) {
          formulaire.setError("installment", {
            message: `Indiquez un montant valide en ${devise}.`,
          });
          return;
        }
        await demander.mutateAsync({
          ...saisie,
          amount_minor: montant,
          installment_minor: part,
          currency: devise,
        });
      }}
    >
      <ChampRecherche<EmployePaye>
        nom="employee_id"
        libelle="Employé"
        chemin="/payroll/employees"
        cleDe={(e) => e.id}
        libelleDe={(e) => e.display_name}
        detailDe={(e) =>
          e.contract ? e.employee_number : "sans contrat actif"
        }
        invite="Rechercher un employé"
        surChoix={setEmploye}
      />
      <ChampTexte
        nom="amount"
        libelle={employe ? `Montant en ${devise}` : "Montant"}
        inputMode="decimal"
        aide={
          employe
            ? `Dans la devise de son contrat (${devise}).`
            : "La devise est celle du contrat de l'employé."
        }
      />
      <ChampTexte
        nom="installment"
        libelle="Retenue maximale par mois"
        inputMode="decimal"
        facultatif
        aide="Vide : l'avance est retenue dès le prochain cycle, dans la limite du net."
      />
      <ChampDate
        nom="request_date"
        libelle="Accordée le"
        max={aujourdhui()}
      />
      <ChampTexte nom="reason" libelle="Motif" maxLength={300} />
      {/* Elle se range dans le contrat : il faut savoir lequel. */}
      {employe?.contract ? (
        <ChampPiece
          key={employe.contract.id}
          aide="Demande signée ou justificatif. Seules les personnes qui voient les salaires l'ouvrent."
          rangement={{
            type: "contract",
            id: employe.contract.id,
            titre: `Avance sur salaire, ${employe.display_name}`,
          }}
          recherche={{
            owner_type: "contract",
            owner_id: employe.contract.id,
          }}
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer l'avance"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

function StatutDeLAvance({ statut }: { statut: StatutAvance }) {
  if (statut === "requested") {
    return (
      <Statut ton="warning" icone={Clock}>
        {STATUTS_AVANCE[statut]}
      </Statut>
    );
  }
  return <Statut>{STATUTS_AVANCE[statut]}</Statut>;
}

export function OngletAvances() {
  const liste = useListe<Avance>("/payroll/advances", { filtres: ["status"] });
  const [saisie, setSaisie] = React.useState(false);
  const [aApprouver, setAApprouver] = React.useState<Avance | null>(null);
  const [aAnnuler, setAAnnuler] = React.useState<Avance | null>(null);
  const [aRembourser, setARembourser] = React.useState<Avance | null>(null);
  const [piece, setPiece] = React.useState<string | null>(null);
  const fermerPiece = React.useCallback(() => setPiece(null), []);
  const { souscrit } = usePermissions();
  // Trier par un montant masqué n'aurait aucun effet.
  const montantsLisibles =
    liste.lecture.data?.items.some((a) => a.amount_minor !== null) ?? false;
  const approuver = useEcriture<Avance, Avance>({
    chemin: ({ id }) => `/payroll/advances/${id}/approve`,
    corps: () => ({}),
    invalide: ["/payroll"],
    succes: "Avance approuvée.",
    apresSucces: () => setAApprouver(null),
  });
  const annuler = useEcriture<{ avance: Avance; reason: string }, Avance>({
    chemin: ({ avance }) => `/payroll/advances/${avance.id}/cancel`,
    corps: ({ reason }) => ({ reason }),
    invalide: ["/payroll"],
    succes: "Avance annulée.",
  });
  const enregistrer = (
    <SiPermission code="salary.manage">
      <Button onClick={() => setSaisie(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Enregistrer une avance
      </Button>
    </SiPermission>
  );
  return (
    <>
      <TableauListe
        liste={liste}
        legende="Avances sur salaire"
        entite={{ singulier: "avance", pluriel: "avances" }}
        recherche="Rechercher un employé"
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: (Object.keys(STATUTS_AVANCE) as StatutAvance[]).map(
              (statut) => ({
                valeur: statut,
                libelle: STATUTS_AVANCE[statut],
              }),
            ),
          },
        ]}
        commandes={enregistrer}
        cle={(avance) => avance.id}
        colonnes={[
          {
            cle: "employee",
            titre: "Employé",
            triable: true,
            rendu: (a) => (
              <span className="flex items-center gap-3">
                <Initiales nom={a.employee.display_name} />
                <span className="font-semibold">{a.employee.display_name}</span>
              </span>
            ),
          },
          { cle: "reason", titre: "Motif", rendu: (a) => a.reason },
          {
            cle: "request_date",
            titre: "Accordée le",
            triable: true,
            secondaire: true,
            mobile: "precision",
            rendu: (a) => formatDate(a.request_date),
          },
          {
            cle: "amount",
            titre: "Montant",
            triable: montantsLisibles,
            alignement: "droite",
            mobile: "masquee",
            rendu: (a) => (
              <MontantPaie valeur={a.amount_minor} devise={a.currency} />
            ),
          },
          {
            cle: "remaining",
            titre: "Reste dû",
            triable: montantsLisibles,
            alignement: "droite",
            mobile: "valeur",
            rendu: (a) => (
              <MontantPaie valeur={a.remaining_minor} devise={a.currency} />
            ),
          },
          {
            cle: "status",
            titre: "Statut",
            rendu: (a) => <StatutDeLAvance statut={a.status} />,
          },
        ]}
        actions={(avance) => (
          <MenuActions
            libelle={`Actions sur l'avance de ${avance.employee.display_name}`}
            actions={[
              souscrit("documents") &&
                avance.document_id !== null && {
                  libelle: "Ouvrir la pièce",
                  icone: FileText,
                  surChoix: () => setPiece(avance.document_id),
                },
              avance.can_approve && {
                libelle: "Approuver…",
                icone: CircleCheck,
                surChoix: () => setAApprouver(avance),
              },
              avance.can_repay && {
                libelle: "Noter un remboursement…",
                icone: HandCoins,
                surChoix: () => setARembourser(avance),
              },
              avance.can_cancel && {
                libelle: "Annuler…",
                icone: Ban,
                destructive: true,
                surChoix: () => setAAnnuler(avance),
              },
            ]}
          />
        )}
        vide={
          <EmptyState
            title="Aucune avance n'est enregistrée."
            description="Une avance approuvée se retient sur les paies suivantes, sans jamais rendre le net négatif."
            action={enregistrer}
          />
        }
      />
      <Sheet open={saisie} onOpenChange={setSaisie}>
        <SheetContent titre="Enregistrer une avance">
          <FormulaireAvance surFermeture={() => setSaisie(false)} />
        </SheetContent>
      </Sheet>
      {piece ? <PieceOuverte id={piece} surFermeture={fermerPiece} /> : null}
      <FeuilleRemboursement
        avance={aRembourser}
        surFermeture={() => setARembourser(null)}
      />
      <ConfirmDialog
        open={aApprouver !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setAApprouver(null);
        }}
        title="Approuver cette avance"
        description={
          aApprouver ? (
            <p>
              {aApprouver.employee.display_name}, {aApprouver.reason}.{" "}
              {aApprouver.amount_minor === null
                ? "Le montant est masqué pour votre rôle."
                : `Montant : ${texteMontant(aApprouver.amount_minor, aApprouver.currency)}.`}{" "}
              Elle sera retenue sur les prochaines paies.
            </p>
          ) : null
        }
        confirmLabel="Approuver l'avance"
        loadingLabel="Approbation…"
        loading={approuver.isPending}
        error={approuver.error?.message}
        onConfirm={() => {
          if (aApprouver) approuver.mutate(aApprouver);
        }}
      />
      <DialogueMotif
        ouvert={aAnnuler !== null}
        surFermeture={() => setAAnnuler(null)}
        titre="Annuler cette avance"
        description="L'avance ne sera pas retenue. Elle reste dans la liste avec votre motif."
        aide="Il reste visible sur l'avance."
        action="Annuler l'avance"
        actionEnCours="Annulation…"
        retour="Garder l'avance"
        destructif
        surEnvoi={(reason) =>
          aAnnuler
            ? annuler.mutateAsync({ avance: aAnnuler, reason })
            : Promise.resolve()
        }
      />
    </>
  );
}
