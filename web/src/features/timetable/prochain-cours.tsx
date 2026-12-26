"use client";

import Link from "next/link";
import { MapPin } from "lucide-react";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { Registre } from "@/components/patterns/avancement";
import { Button } from "@/components/ui/button";
import { lienAppelDuCours } from "@/features/attendance/liens";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import { useMaintenant } from "./maintenant";
import { enMinutes, nomJour, prochainCours } from "./semaine";
import { compter } from "./signalements";
import type { CoursPlanifie } from "./types";

/** Le prochain cours de l'enseignant : l'heure, la classe, la salle, l'appel. */
export function ProchainCours({ cours }: { cours: readonly CoursPlanifie[] }) {
  const maintenant = useMaintenant();
  const { peut } = usePermissions();
  const proche = prochainCours(cours, maintenant);
  if (!proche) return null;
  const { cours: suivant, moment } = proche;
  const jour = nomJour(suivant.day_of_week).toLowerCase();
  const titre = {
    "en-cours": "En ce moment",
    "aujourd-hui": "Prochain cours",
    "plus-tard": `Prochain cours, ${jour}`,
  }[moment];
  const duJour = cours.filter((c) => c.day_of_week === maintenant.jour);
  const donnes = duJour.filter(
    (c) => enMinutes(c.end_time) <= maintenant.minutes,
  ).length;
  return (
    <section
      aria-label={titre}
      className={cn(
        "sans-impression flex flex-wrap items-end justify-between gap-x-8 gap-y-5 rounded-xl p-5 md:p-6",
        APLATS[aplatMatiere(suivant.subject.name)],
      )}
    >
      <div className="flex min-w-0 flex-col gap-3">
        <p className="text-small font-semibold">{titre}</p>
        <p className="text-display font-semibold tabular">
          {suivant.start_time}
          <span className="text-title font-medium tracking-normal">
            {" "}
            à {suivant.end_time}
          </span>
        </p>
        <div className="flex flex-col gap-0.5">
          <p className="text-title font-semibold">
            {suivant.class.display_name}
          </p>
          <p className="flex flex-wrap items-center gap-x-3 text-small">
            {suivant.subject.name}
            {suivant.room ? (
              <span className="inline-flex items-center gap-1">
                <MapPin aria-hidden="true" strokeWidth={1.9} className="size-4" />
                {suivant.room.name}
              </span>
            ) : null}
          </p>
          {suivant.replaces ? (
            <p className="text-small">
              Vous remplacez {suivant.replaces.display_name}.
            </p>
          ) : null}
        </div>
      </div>
      <div className="flex flex-col items-start gap-4 md:items-end">
        {duJour.length > 0 ? (
          <div className="flex items-center gap-2.5 text-small">
            <Registre
              fait={donnes}
              total={duJour.length}
              libelle={`${compter(donnes, "cours donné", "cours donnés")} sur ${duJour.length} aujourd'hui`}
            />
            <span aria-hidden="true">
              {donnes} sur {duJour.length} aujourd&apos;hui
            </span>
          </div>
        ) : null}
        {moment !== "plus-tard" && peut("attendance.create") ? (
          <Button asChild>
            <Link href={lienAppelDuCours(suivant.class.id, suivant.slot_id)}>
              Faire l&apos;appel
            </Link>
          </Button>
        ) : null}
      </div>
    </section>
  );
}
