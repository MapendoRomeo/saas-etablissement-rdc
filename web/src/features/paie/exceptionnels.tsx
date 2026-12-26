"use client";

/** Somme versée à une personne sans contrat ce mois-là, avec son motif (BR-PAY-02). */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampRecherche,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Initiales } from "@/components/patterns/initiales";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { MontantPaie } from "@/features/paie/affichage";
import {
  ChampPiece,
  PieceJointe,
  pieceOptionnelle,
} from "@/features/paie/piece";
import type {
  CycleDetail,
  EmployePaye,
  EmployeRef,
  VersementExceptionnel,
} from "@/features/paie/types";
import { enUniteMineure, type Currency } from "@/lib/format";

/** Corps attendu par l'API. */
export type SaisieExceptionnelle = {
  employee_id: string;
  amount_minor: number;
  currency: Currency;
  reason: string;
  document_id: string | null;
};

const schema = z.object({
  employee_id: choixRequis("Choisissez la personne."),
  amount: z.string().trim().min(1, "Indiquez la somme."),
  currency: z.enum(["USD", "CDF"]),
  reason: z
    .string()
    .trim()
    .min(5, "Expliquez en quelques mots (5 caractères au moins).")
    .max(300, "300 caractères au maximum."),
  document_id: pieceOptionnelle(),
});

function FormulaireExceptionnel({
  cycle,
  employe,
  surFermeture,
  surEnvoi,
}: {
  cycle: CycleDetail;
  /** Connu quand on part d'une anomalie du cycle. */
  employe: EmployeRef | null;
  surFermeture: () => void;
  surEnvoi: (somme: SaisieExceptionnelle) => Promise<unknown>;
}) {
  const [nom, setNom] = React.useState(employe?.display_name ?? "");
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      employee_id: employe?.id ?? "",
      amount: "",
      currency: cycle.base_currency,
      reason: "",
      document_id: "",
    },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      correspondances={{
        "inclusions.0.employee_id": "employee_id",
        "inclusions.0.amount_minor": "amount",
        "inclusions.0.reason": "reason",
        "inclusions.0.document_id": "document_id",
      }}
      surEnvoi={async ({ amount, ...somme }) => {
        const montant = enUniteMineure(amount, somme.currency);
        if (!montant) {
          formulaire.setError("amount", {
            message: `Indiquez un montant valide en ${somme.currency}.`,
          });
          return;
        }
        await surEnvoi({ ...somme, amount_minor: montant });
        surFermeture();
      }}
    >
      {employe ? (
        <p className="text-small">
          <span className="font-semibold">{employe.display_name}</span> n&apos;a
          pas de contrat ce mois-là.
        </p>
      ) : (
        <ChampRecherche<EmployePaye>
          nom="employee_id"
          libelle="Personne"
          aide="Sous contrat ce mois-là, elle reçoit une prime, pas un versement exceptionnel."
          chemin="/payroll/employees"
          // Un solde se verse souvent après le départ.
          parametres={{ include_left: true }}
          cleDe={(e) => e.id}
          libelleDe={(e) => e.display_name}
          detailDe={(e) =>
            e.contract
              ? "sous contrat"
              : e.status === "terminated"
                ? "a quitté l'école"
                : e.function_title
          }
          invite="Rechercher une personne"
          surChoix={(e) => setNom(e?.display_name ?? "")}
        />
      )}
      <ChampSegmente
        nom="currency"
        libelle="Devise"
        segments={[
          { valeur: "USD", libelle: "USD" },
          { valeur: "CDF", libelle: "CDF" },
        ]}
      />
      <ChampTexte
        nom="amount"
        // Un correctif ne verse que l'écart : saisir le seul complément ferait du reste
        // un trop-perçu.
        libelle={
          cycle.corrects_run_id ? "Somme totale pour ce mois" : "Somme à verser"
        }
        inputMode="decimal"
        aide={
          cycle.corrects_run_id
            ? "Ce qui lui a déjà été versé pour ce mois en est déduit : seul l'écart part."
            : "Versée telle quelle : ni rubrique, ni avance retenue."
        }
      />
      <ChampTexte
        nom="reason"
        libelle="Motif"
        aide="Il figure sur la fiche de paie, et la personne qui approuve le lit."
        maxLength={300}
      />
      <ChampPiece
        aide="Décision, facture ou décompte. Seules les personnes qui voient les salaires l'ouvrent."
        rangement={{
          type: "school",
          id: null,
          titre: ["Versement exceptionnel", nom, cycle.period_label.toLowerCase()]
            .filter(Boolean)
            .join(", "),
        }}
        recherche={{ owner_type: "school" }}
      />
      <ActionsFormulaire
        libelle="Ajouter et recalculer"
        libelleEnCours="Calcul en cours…"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

export function FeuilleExceptionnelle({
  ouverte,
  ...props
}: React.ComponentProps<typeof FormulaireExceptionnel> & {
  ouverte: boolean;
}) {
  return (
    <Sheet
      open={ouverte}
      onOpenChange={(prochain) => {
        if (!prochain) props.surFermeture();
      }}
    >
      <SheetContent titre="Verser une somme exceptionnelle">
        <FormulaireExceptionnel {...props} />
      </SheetContent>
    </Sheet>
  );
}

/** Personnes payées sans contrat ce mois-là, et pourquoi. */
export function SectionExceptionnels({
  sommes,
  surRetrait,
  enCours,
}: {
  sommes: readonly VersementExceptionnel[];
  /** Absent : le cycle n'est plus modifiable par cet utilisateur. */
  surRetrait?: (employe: EmployeRef) => void;
  enCours: boolean;
}) {
  if (sommes.length === 0) return null;
  return (
    <SectionPage titre={`Versements exceptionnels (${sommes.length})`}>
      <ul className="flex flex-col">
        {sommes.map((somme) => {
          const { employee, reason, included_by } = somme;
          return (
            <li
              key={employee.id}
              className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-separateur py-3 text-small last:border-b-0"
            >
              <Initiales nom={employee.display_name} />
              <div className="min-w-0 flex-1 basis-60">
                <p className="font-medium">{employee.display_name}</p>
                <p className="text-texte-2">
                  Sans contrat ce mois-là. {reason}, par {included_by.label}
                </p>
              </div>
              <span className="font-semibold">
                <MontantPaie
                  valeur={somme.amount_minor}
                  devise={somme.currency}
                />
              </span>
              <PieceJointe
                id={somme.document_id}
                description={`Ouvrir la pièce du versement exceptionnel de ${employee.display_name}`}
              />
              {surRetrait ? (
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={enCours}
                  onClick={() => surRetrait(employee)}
                  aria-label={`Retirer le versement exceptionnel de ${employee.display_name}`}
                >
                  Retirer
                </Button>
              ) : null}
            </li>
          );
        })}
      </ul>
    </SectionPage>
  );
}
