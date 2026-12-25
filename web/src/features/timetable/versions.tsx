"use client";

import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useLecture } from "@/lib/api/requetes";
import { formatDateHeure } from "@/lib/format";
import { compter } from "./signalements";
import type { Reference, VersionPassee } from "./types";

const STATUTS: Record<VersionPassee["status"], string> = {
  draft: "Brouillon",
  published: "Publiée",
  archived: "Archivée",
};

/** Versions successives : une version remplacée reste consultable. */
export function Versions({
  classe,
  ouvert,
  surFermeture,
  surChoix,
}: {
  classe: Reference;
  ouvert: boolean;
  surFermeture: () => void;
  surChoix: (version: VersionPassee) => void;
}) {
  const lecture = useLecture<{ items: VersionPassee[] }>(
    ouvert ? `/timetable/classes/${classe.id}/history` : null,
    { fraicheur: 0 },
  );
  return (
    <Sheet
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant) surFermeture();
      }}
    >
      <SheetContent titre="Versions" description={classe.display_name}>
        <EtatLecture
          lecture={lecture}
          titreErreur="Les versions n'ont pas pu être chargées."
          chargement={<SkeletonTable rows={3} label="Chargement des versions…" />}
          estVide={({ items }) => items.length === 0}
          vide={
            <p className="text-small text-texte-2">
              Aucune version n&apos;a encore été enregistrée.
            </p>
          }
        >
          {({ items }) => (
            <ul className="flex flex-col">
              {items.map((version) => (
                <li
                  key={version.revision}
                  className="flex items-center gap-4 border-b border-separateur py-3 last:border-b-0"
                >
                  <div className="flex min-w-0 flex-1 flex-col gap-0.5 text-small">
                    <span className="font-medium">
                      {[
                        `Version ${version.revision}`,
                        version.period?.name,
                        STATUTS[version.status],
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                    <span className="text-caption text-texte-2">
                      {version.published_at
                        ? `Publiée le ${formatDateHeure(version.published_at)}${version.published_by?.label ? ` par ${version.published_by.label}` : ""}`
                        : `Modifiée le ${formatDateHeure(version.updated_at)}`}
                      {" · "}
                      {compter(version.entry_count, "séance", "séances")}
                    </span>
                  </div>
                  <Button
                    variant="ghost"
                    aria-label={`Consulter la version ${version.revision}`}
                    onClick={() => surChoix(version)}
                  >
                    Consulter
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </EtatLecture>
      </SheetContent>
    </Sheet>
  );
}
