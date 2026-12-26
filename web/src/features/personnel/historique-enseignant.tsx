"use client";

/** Historique d'un enseignant (FR-TCH-009) : tout ce qu'il a tenu, année par année. */

import * as React from "react";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { Pagination } from "@/features/compte/pagination";
import { periode } from "@/features/personnel/libelles";
import {
  datesDuRemplacement,
  objetDuRemplacement,
} from "@/features/personnel/remplacements";
import type { LigneHistorique } from "@/features/personnel/types";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";

const PAR_PAGE = 50;

/** « Remplaçait Kalala Grâce » ; vide pour ses propres affectations. */
function role({ kind, other }: LigneHistorique): string | null {
  if (kind === "substitute") return `À la place de ${other?.display_name}`;
  if (kind === "replaced") return `Remplacé par ${other?.display_name}`;
  return null;
}

function dates({ kind, start_date, end_date }: LigneHistorique): string {
  if ((kind === "substitute" || kind === "replaced") && end_date) {
    const texte = datesDuRemplacement({ start_date, end_date });
    return texte.charAt(0).toUpperCase() + texte.slice(1);
  }
  return periode(start_date, end_date);
}

function etat({ status, start_date, end_date }: LigneHistorique): string {
  if (status === "cancelled") return "Annulé";
  if (status === "suspended") return "Suspendu";
  const jour = aujourdhui();
  if (start_date > jour) return "À venir";
  if (status === "ended" || status === "replaced") return "Terminé";
  return end_date && end_date < jour ? "Terminé" : "En cours";
}

function ParAnnee({ lignes }: { lignes: readonly LigneHistorique[] }) {
  const annees = [...new Set(lignes.map(({ year }) => year.name))];
  return annees.map((annee) => (
    <section key={annee} aria-label={`Année ${annee}`}>
      <h3 className="text-small font-semibold">{annee}</h3>
      <ul className="flex flex-col">
        {lignes
          .filter(({ year }) => year.name === annee)
          .map((ligne) => (
            <li
              key={`${ligne.kind}-${ligne.id}`}
              className="flex items-start justify-between gap-4 border-b border-separateur py-2.5 text-small last:border-b-0"
            >
              <span className="flex min-w-0 flex-col">
                <span className="font-medium">{objetDuRemplacement(ligne)}</span>
                {role(ligne) ? <span>{role(ligne)}</span> : null}
                <span className="text-texte-2">{dates(ligne)}</span>
              </span>
              <span className="shrink-0 text-texte-2">{etat(ligne)}</span>
            </li>
          ))}
      </ul>
    </section>
  ));
}

export function HistoriqueEnseignant({
  enseignant,
  nom,
  ouvert,
  surFermeture,
}: {
  enseignant: string;
  nom: string;
  ouvert: boolean;
  surFermeture: () => void;
}) {
  const [page, setPage] = React.useState(1);
  const lecture = useLecture<PageApi<LigneHistorique>>(
    ouvert ? `/staff/teachers/${enseignant}/history` : null,
    {
      parametres: { page, page_size: PAR_PAGE },
      garderPrecedent: true,
    },
  );
  return (
    <Sheet
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant) surFermeture();
      }}
    >
      <SheetContent
        titre="Historique"
        description={`Classes, cours et remplacements de ${nom}.`}
      >
        <EtatLecture
          lecture={lecture}
          titreErreur="L'historique n'a pas pu être chargé."
          chargement={<SkeletonTable rows={4} columns={2} />}
          estVide={({ total }) => total === 0}
          vide={
            <p className="text-small text-texte-2">
              Aucun cours ni aucune classe ne lui a encore été confié.
            </p>
          }
        >
          {({ items, total }) => (
            <div className="flex flex-col gap-6">
              <ParAnnee lignes={items} />
              <Pagination
                libelle="Pagination de l'historique"
                page={page}
                pages={Math.ceil(total / PAR_PAGE)}
                surPage={setPage}
              />
            </div>
          )}
        </EtatLecture>
      </SheetContent>
    </Sheet>
  );
}
