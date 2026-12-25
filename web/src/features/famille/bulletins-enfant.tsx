"use client";

/** Bulletins publiés et leur PDF (UX-PAR-02, US-21-06). */

import { CircleDot } from "lucide-react";
import { APLATS } from "@/components/patterns/aplats";
import { Anneau } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { StatusBadge } from "@/components/patterns/status-badge";
import { BoutonFichier } from "@/features/famille/bouton-fichier";
import { SqueletteAplats } from "@/features/famille/ligne";
import {
  FRAICHEUR,
  formatPourcentage,
  formatRang,
  nomFichier,
  titreBulletin,
} from "@/features/famille/textes";
import type { Bulletin } from "@/features/famille/types";
import { telecharger } from "@/lib/api/client";
import { useInvalider, useLecture } from "@/lib/api/requetes";
import { formatLongDate } from "@/lib/format";
import { cn } from "@/lib/utils";

/** Le plus récent se lit en grand, sur son aplat ; les précédents en dessous. */
function LigneBulletin({
  bulletin,
  dernier,
  surLecture,
}: {
  bulletin: Bulletin;
  dernier: boolean;
  surLecture: () => void;
}) {
  const titre = titreBulletin(bulletin);
  const pourcentage = formatPourcentage(bulletin.percentage);
  return (
    <li
      className={cn(
        "flex flex-col gap-5",
        dernier
          ? cn("rounded-xl p-5 md:p-7", APLATS.lilas)
          : "border-b border-separateur py-5 last:border-b-0",
      )}
    >
      <div
        className={cn(
          "flex items-center gap-5",
          dernier ? "max-md:flex-col max-md:items-start md:gap-8" : "justify-between",
        )}
      >
        {dernier ? (
          <Anneau
            fait={Number(bulletin.percentage)}
            total={100}
            libelle={`${pourcentage} des points`}
            className="shrink-0 max-md:self-center"
          >
            <GrandChiffre className="text-title">{pourcentage}</GrandChiffre>
          </Anneau>
        ) : null}
        <div className="flex min-w-0 flex-col gap-1">
          <span className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
            <span
              className={cn(
                "font-semibold",
                dernier ? "text-heading" : "text-title",
              )}
            >
              {titre}
            </span>
            {bulletin.unread ? (
              <StatusBadge tone="info" icon={CircleDot}>
                Nouveau
              </StatusBadge>
            ) : null}
          </span>
          <span className={cn(dernier ? "text-headline font-semibold" : "text-body")}>
            {[
              formatRang(bulletin.rank, bulletin.class_size),
              bulletin.decision,
            ]
              .filter(Boolean)
              .join(" · ")}
          </span>
          <span className={cn("text-small", !dernier && "text-texte-2")}>
            {bulletin.class.display_name} · {bulletin.year.name}
            <br />
            Publié le {formatLongDate(bulletin.published_at)}
          </span>
        </div>
        {dernier ? null : (
          <GrandChiffre className="shrink-0 text-heading">
            {pourcentage}
          </GrandChiffre>
        )}
      </div>
      <BoutonFichier
        principal={dernier}
        libelle="Ouvrir le bulletin (PDF)"
        description={`Ouvrir le bulletin en PDF : ${titre}, ${bulletin.year.name}`}
        ouvrir={() =>
          telecharger(
            `/report-cards/${bulletin.id}/pdf`,
            `${nomFichier("bulletin", titre, bulletin.year.name)}.pdf`,
          )
        }
        surOuverture={surLecture}
      />
    </li>
  );
}

export function BulletinsDeLEnfant({ eleveId }: { eleveId: string }) {
  const bulletins = useLecture<{ items: Bulletin[] }>(
    `/family/children/${eleveId}/report-cards`,
    { fraicheur: FRAICHEUR },
  );
  const invalider = useInvalider();
  return (
    <EtatLecture
      lecture={bulletins}
      titreErreur="Les bulletins n'ont pas pu être chargés."
      chargement={
        <SqueletteAplats
          nombre={1}
          className="h-64"
          libelle="Chargement des bulletins…"
        />
      }
      estVide={({ items }) => items.length === 0}
      vide={
        <EmptyState
          title="Aucun bulletin n'est encore publié."
          description="Il apparaîtra ici dès que l'école l'aura publié."
        />
      }
    >
      {({ items }) => (
        <ul aria-label="Bulletins publiés" className="max-w-texte">
          {items.map((bulletin, rang) => (
            <LigneBulletin
              key={bulletin.id}
              bulletin={bulletin}
              dernier={rang === 0}
              // L'ouverture vaut lecture : « Nouveau » et l'alerte de
              // l'accueil disparaissent.
              surLecture={() => {
                if (bulletin.unread) void invalider("/family/children");
              }}
            />
          ))}
        </ul>
      )}
    </EtatLecture>
  );
}
