"use client";

/**
 * Fiches qui se ressemblent (FR-STD-003, UX-STD-07). L'école compare et décide :
 * rien n'est fusionné. Archiver la fiche en trop, ou dire que ce sont deux élèves,
 * fait sortir la paire de la liste.
 */

import * as React from "react";
import Link from "next/link";
import { AlerteErreur } from "@/components/patterns/alerte";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import type { Colonne } from "@/components/patterns/tableau";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Button } from "@/components/ui/button";
import { LIBELLES_STATUT_ELEVE } from "@/features/eleves/libelles";
import type { LigneEleve, PaireDoublon } from "@/features/eleves/types";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

/** Ce qui permet de reconnaître une fiche, sans l'ouvrir. */
export function precisionsEleve(eleve: LigneEleve): string {
  return [
    eleve.matricule,
    eleve.birth_date ? `né(e) le ${formatDate(eleve.birth_date)}` : null,
    eleve.class?.display_name ??
      (eleve.draft_enrollment
        ? `préinscrit en ${eleve.draft_enrollment.class.display_name}`
        : "sans classe"),
    eleve.status === "active"
      ? null
      : LIBELLES_STATUT_ELEVE[eleve.status].toLowerCase(),
  ]
    .filter(Boolean)
    .join(" · ");
}

function Fiche({ eleve }: { eleve: LigneEleve }) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <Link
        href={`/eleves/${eleve.id}`}
        className="font-semibold text-action underline-offset-4 hover:underline"
      >
        {eleve.display_name}
      </Link>
      <span className="text-caption font-normal text-texte-2">
        {precisionsEleve(eleve)}
      </span>
    </div>
  );
}

const COLONNES: readonly Colonne<PaireDoublon>[] = [
  {
    cle: "premiere",
    titre: "Élève",
    rendu: ({ students }) => <Fiche eleve={students[0]} />,
  },
  {
    cle: "seconde",
    titre: "Ressemble à",
    rendu: ({ students }) => <Fiche eleve={students[1]} />,
  },
  {
    cle: "reasons",
    titre: "Ce qui les rapproche",
    mobile: "precision",
    rendu: ({ reasons, dismissed_at, dismissed_by }) => (
      <div className="flex flex-col gap-0.5">
        <span>{reasons.join(", ")}</span>
        {dismissed_at ? (
          <span className="text-caption text-texte-2">
            Écartée le {formatDate(dismissed_at)}
            {dismissed_by ? ` par ${dismissed_by}` : ""}
          </span>
        ) : null}
      </div>
    ),
  },
];

const A_VERIFIER = "verifier";
const ECARTEES = "ecartees";

export function EcranDoublons() {
  const { peut } = usePermissions();
  return peut("student.update") ? <Doublons /> : <AccesRefuse />;
}

function Doublons() {
  const liste = useListe<PaireDoublon>("/students/duplicates", {
    filtres: ["dismissed"],
  });
  const ecartees = liste.valeurs.dismissed === "true";
  const cle = ({ students }: PaireDoublon) =>
    `${students[0].id}-${students[1].id}`;
  const decider = useEcriture<PaireDoublon>({
    chemin: `/students/duplicates/${ecartees ? "restore" : "dismiss"}`,
    corps: ({ students }) => ({ student_ids: students.map(({ id }) => id) }),
    invalide: ["/students/duplicates"],
    succes: ecartees
      ? "La paire est de nouveau à vérifier."
      : "Paire écartée. Les deux fiches ne changent pas.",
  });
  return (
    <CorpsPage>
      <EntetePage
        titre="Doublons possibles"
        parent={{ href: "/eleves", libelle: "Élèves" }}
        contexte="Ouvrez les deux fiches pour comparer. Si c'est le même élève, gardez la plus complète et archivez l'autre."
      />
      <ChoixSegmente
        libelle="Paires montrées"
        segments={[
          { valeur: A_VERIFIER, libelle: "À vérifier" },
          { valeur: ECARTEES, libelle: "Écartées" },
        ]}
        valeur={ecartees ? ECARTEES : A_VERIFIER}
        surChangement={(valeur) =>
          liste.modifier({ dismissed: valeur === ECARTEES ? "true" : null })
        }
      />
      {decider.error ? (
        <AlerteErreur
          titre={decider.error.message}
          requestId={decider.error.requestId}
        />
      ) : null}
      <TableauListe
        // Les deux listes se choisissent au-dessus : pas de filtre à effacer.
        liste={{ ...liste, filtree: false }}
        legende={ecartees ? "Paires écartées" : "Fiches qui se ressemblent"}
        entite={{ singulier: "paire", pluriel: "paires" }}
        cle={cle}
        colonnes={COLONNES}
        actions={(paire) => (
          <Button
            variant="secondary"
            size="sm"
            loading={
              decider.isPending &&
              decider.variables !== undefined &&
              cle(decider.variables) === cle(paire)
            }
            loadingText="Un instant…"
            aria-label={`${
              ecartees ? "Remettre à vérifier" : "Ce sont deux élèves"
            } : ${paire.students.map((e) => e.display_name).join(" et ")}`}
            onClick={() => decider.mutate(paire)}
          >
            {ecartees ? "Remettre à vérifier" : "Ce sont deux élèves"}
          </Button>
        )}
        vide={
          ecartees ? (
            <EmptyState title="Aucune paire n'est écartée." />
          ) : (
            <EmptyState
              title="Aucune fiche ne se ressemble."
              description="Noms, dates de naissance, tuteurs et téléphones sont comparés à chaque visite."
            />
          )
        }
      />
    </CorpsPage>
  );
}
