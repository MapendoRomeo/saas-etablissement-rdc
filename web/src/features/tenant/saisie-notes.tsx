"use client";

import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  Formulaire,
  RangeeChamps,
  dateOptionnelle,
  useFormulaire,
} from "@/components/formulaire";
import { versDateLocale, versInstant } from "@/features/tenant/fuseau";
import type { Periode } from "@/features/tenant/types";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useInvalider } from "@/lib/api/requetes";
import { useSession } from "@/lib/session";

const schemaFenetre = z
  .object({
    grading_open_at: dateOptionnelle(),
    grading_close_at: dateOptionnelle(),
  })
  .refine(
    ({ grading_open_at: debut, grading_close_at: fin }) =>
      !debut || !fin || debut <= fin,
    {
      path: ["grading_close_at"],
      message: "Le dernier jour doit suivre le premier.",
    },
  );

/** Jours où les enseignants saisissent les notes d'une période ouverte. */
export function FormulaireSaisieNotes({
  periode,
  surFin,
}: {
  periode: Periode;
  surFin: () => void;
}) {
  const { timezone } = useSession().tenant;
  const invalider = useInvalider();
  const formulaire = useFormulaire({
    schema: schemaFenetre,
    valeurs: {
      grading_open_at: versDateLocale(periode.grading_open_at, timezone),
      grading_close_at: versDateLocale(periode.grading_close_at, timezone),
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaFenetre>, Periode>({
    methode: "PUT",
    chemin: `/academics/periods/${periode.id}`,
    corps: ({ grading_open_at: debut, grading_close_at: fin }) => ({
      name: periode.name,
      start_date: periode.start_date,
      end_date: periode.end_date,
      version: periode.version,
      grading_open_at: debut && versInstant(debut, "00:00:00", timezone),
      grading_close_at: fin && versInstant(fin, "23:59:59", timezone),
    }),
    invalide: ["/academics/years"],
    succes: "Dates de saisie enregistrées.",
    apresSucces: surFin,
  });
  return (
    <div className="flex flex-col gap-4">
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={() => {
          void invalider("/academics/years");
          surFin();
        }}
      />
      <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
        <RangeeChamps>
          <ChampDate nom="grading_open_at" libelle="Premier jour" facultatif />
          <ChampDate nom="grading_close_at" libelle="Dernier jour" facultatif />
        </RangeeChamps>
        <ActionsFormulaire
          libelle="Enregistrer les dates"
          surAnnulation={surFin}
        />
      </Formulaire>
    </div>
  );
}
