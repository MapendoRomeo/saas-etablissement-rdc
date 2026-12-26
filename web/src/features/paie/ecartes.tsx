"use client";

/** Employés qu'un cycle ne paie pas (FR-HR-008) : à sa préparation, puis tant qu'il
 * n'est pas approuvé. */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  EmployesCoches,
  cochees,
  correspondancesCoches,
  exigerMotifs,
  reglesCoches,
} from "@/features/paie/employes-coches";
import type { CycleDetail, EmployePaye } from "@/features/paie/types";

export const reglesEcartes = reglesCoches;

export const exigerMotifsEcartes = (
  contexte: z.RefinementCtx,
  ecartes: z.output<typeof reglesCoches>,
) =>
  exigerMotifs(
    contexte,
    "ecartes",
    ecartes,
    5,
    "Expliquez en quelques mots (5 caractères au moins).",
  );

/** Corps attendu par l'API. */
export const exclusionsSaisies = (ecartes: z.output<typeof reglesCoches>) =>
  cochees(ecartes).map(({ id, motif }) => ({ employee_id: id, reason: motif }));

export const correspondancesEcartes = (
  ecartes: z.output<typeof reglesCoches>,
) => correspondancesCoches("ecartes", "exclusions", "employee_id", ecartes);

/** Le personnel du mois, à cocher ; « 2026-12 » pour un mois. */
export function EmployesAEcarter({
  mois,
  deja = [],
}: {
  mois: string;
  /** Déjà écartés : ils sont listés plus bas sur le cycle. */
  deja?: readonly string[];
}) {
  return (
    <EmployesCoches<EmployePaye>
      nom="ecartes"
      legende="Employés à ne pas payer dans ce cycle"
      chemin="/payroll/employees"
      parametres={{ month: mois }}
      nomDe={({ display_name }) => display_name}
      propose={({ id }) => !deja.includes(id)}
      libelleMotif="Motif"
      avecRecherche
    />
  );
}

const schema = z
  .object({ ecartes: reglesEcartes })
  .superRefine(({ ecartes }, contexte) => {
    exigerMotifsEcartes(contexte, ecartes);
  });

function FormulaireEcartes({
  cycle,
  surFermeture,
  surEnvoi,
}: {
  cycle: CycleDetail;
  surFermeture: () => void;
  surEnvoi: (
    exclusions: { employee_id: string; reason: string }[],
  ) => Promise<unknown>;
}) {
  const formulaire = useFormulaire({ schema, valeurs: { ecartes: {} } });
  const { ecartes = {} } = formulaire.watch();
  const nombre = cochees(ecartes).length;
  return (
    <Formulaire
      formulaire={formulaire}
      correspondances={correspondancesEcartes(ecartes)}
      surEnvoi={async (saisie) => {
        await surEnvoi(exclusionsSaisies(saisie.ecartes));
        surFermeture();
      }}
    >
      <p className="text-small text-texte-2">
        {cycle.corrects_run_id
          ? "Ce correctif ne changera rien pour eux : ce qu'ils ont déjà reçu leur reste."
          : "Ils ne seront pas payés pour ce mois."}{" "}
        Chacun garde son motif sur le cycle, et peut y revenir avant
        l&apos;approbation.
      </p>
      <EmployesAEcarter
        mois={cycle.period_start.slice(0, 7)}
        deja={cycle.exclusions.map(({ employee }) => employee.id)}
      />
      <ActionsFormulaire
        libelle={
          nombre > 1
            ? `Écarter ${nombre} employés et recalculer`
            : "Écarter et recalculer"
        }
        libelleEnCours="Calcul en cours…"
        desactive={nombre === 0}
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

export function FeuilleEcarter({
  ouverte,
  ...props
}: React.ComponentProps<typeof FormulaireEcartes> & { ouverte: boolean }) {
  return (
    <Sheet
      open={ouverte}
      onOpenChange={(prochain) => {
        if (!prochain) props.surFermeture();
      }}
    >
      <SheetContent titre="Écarter des employés de ce cycle">
        <FormulaireEcartes {...props} />
      </SheetContent>
    </Sheet>
  );
}
