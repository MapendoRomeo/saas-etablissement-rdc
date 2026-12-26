"use client";

/** Remplacements d'une période : leurs dates en mots, et l'arrêt avant l'heure. */

import * as React from "react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import type { Remplacement } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";

/** « le 12/01/2027 », ou « du 12/01/2027 au 20/01/2027 ». */
export const datesDuRemplacement = ({
  start_date,
  end_date,
}: Pick<Remplacement, "start_date" | "end_date">) =>
  start_date === end_date
    ? `le ${formatDate(start_date)}`
    : `du ${formatDate(start_date)} au ${formatDate(end_date)}`;

/** « Mathématiques, 1re A », ou « Titulaire de 1re A ». */
export const objetDuRemplacement = (
  remplacement: Pick<Remplacement, "subject" | "class">,
) =>
  remplacement.subject
    ? `${remplacement.subject.name}, ${remplacement.class.display_name}`
    : `Titulaire de ${remplacement.class.display_name}`;

export function ArretRemplacement({
  remplacement,
  surFermeture,
}: {
  /** `null` : dialogue fermé. */
  remplacement: Remplacement | null;
  surFermeture: () => void;
}) {
  const arreter = useEcriture<Remplacement>({
    chemin: ({ id }) => `/staff/replacements/${id}/cancel`,
    corps: () => ({}),
    invalide: ["/staff", "/timetable", "/attendance"],
    succes: "Remplacement arrêté.",
    apresSucces: surFermeture,
  });
  const enCours = remplacement?.state === "current";
  return (
    <ConfirmDialog
      open={remplacement !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) {
          surFermeture();
          arreter.reset();
        }
      }}
      title={enCours ? "Arrêter ce remplacement ?" : "Annuler ce remplacement ?"}
      description={
        remplacement ? (
          <p>
            {objetDuRemplacement(remplacement)} :{" "}
            {enCours
              ? `${remplacement.substitute.display_name} perd l'accès tout de suite, et ${remplacement.replaced.display_name} reprend aujourd'hui.`
              : `${remplacement.substitute.display_name} ne remplacera pas ${remplacement.replaced.display_name} ${datesDuRemplacement(remplacement)}.`}
          </p>
        ) : null
      }
      confirmLabel={enCours ? "Arrêter" : "Annuler le remplacement"}
      cancelLabel="Le garder"
      variant="destructive"
      loading={arreter.isPending}
      error={arreter.error?.message}
      onConfirm={() => {
        if (remplacement) arreter.mutate(remplacement);
      }}
    />
  );
}
