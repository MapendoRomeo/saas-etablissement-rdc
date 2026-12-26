"use client";

/**
 * Conduite et application de toute une classe, en une grille. Le titulaire y remplit sa
 * classe ; la direction, toutes. Aucun résultat n'y figure : tant qu'un bulletin n'est
 * pas publié, il ne regarde que la direction.
 */

import * as React from "react";
import Link from "next/link";
import { Lock } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useFiltresUrl } from "@/features/academic/filtres-url";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";
import { LIBELLES_STATUT, intitule, pluriel } from "./format";
import type { Echelon, GrilleConduite, LigneConduite } from "./types";

type Valeurs = { conduct: string; application: string };
type Champ = keyof Valeurs;

/** Aucune valeur choisie : un `Select` ne prend pas de valeur vide. */
const AUCUNE = "__aucune__";

function Cellule({
  libelle,
  valeur,
  echelle,
  surChangement,
}: {
  libelle: string;
  valeur: string;
  echelle: readonly Echelon[];
  surChangement: (valeur: string) => void;
}) {
  if (echelle.length === 0) {
    return (
      <Input
        aria-label={libelle}
        value={valeur}
        maxLength={60}
        autoComplete="off"
        onChange={(evenement) => surChangement(evenement.target.value)}
        className="h-11"
      />
    );
  }
  return (
    <Select
      value={valeur || AUCUNE}
      onValueChange={(choix) => surChangement(choix === AUCUNE ? "" : choix)}
    >
      <SelectTrigger aria-label={libelle} className="h-11 w-full">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value={AUCUNE}>Non attribuée</SelectItem>
        {echelle.map(({ code, label }) => (
          <SelectItem key={code} value={code}>
            {code} · {label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

const EN_TETE =
  "h-10 border-b border-separateur px-2 text-left text-caption font-medium text-texte-2 first:pl-0";
const CASE = "border-b border-separateur px-2 py-2 align-middle first:pl-0";

const valeursDe = (ligne: LigneConduite): Valeurs => ({
  conduct: ligne.conduct ?? "",
  application: ligne.application ?? "",
});

function Grille({ grille }: { grille: GrilleConduite }) {
  const [saisies, setSaisies] = React.useState<Record<string, Valeurs>>({});
  const modifiees = grille.items.flatMap((ligne) => {
    const saisie = ligne.id ? saisies[ligne.id] : undefined;
    const avant = valeursDe(ligne);
    return saisie &&
      (saisie.conduct.trim() !== avant.conduct ||
        saisie.application.trim() !== avant.application)
      ? [{ ...saisie, id: ligne.id!, version: ligne.version! }]
      : [];
  });
  useAvertissementSortie(modifiees.length > 0);
  const enregistrer = useEcriture<void, GrilleConduite & { updated: number }>({
    methode: "PUT",
    chemin: "/report-cards/appraisals",
    corps: () => ({
      class_id: grille.class.id,
      period_id: grille.period?.id ?? null,
      entries: modifiees,
    }),
    invalide: ["/report-cards"],
    succes: ({ updated }) =>
      `${pluriel(updated, "élève enregistré", "élèves enregistrés")}.`,
  });
  const relus = modifiees.some(
    ({ id }) => grille.items.find((l) => l.id === id)?.status === "reviewed",
  );
  const modifier = (ligne: LigneConduite, champ: Champ, valeur: string) =>
    setSaisies((avant) => ({
      ...avant,
      [ligne.id!]: {
        ...(avant[ligne.id!] ?? valeursDe(ligne)),
        [champ]: valeur,
      },
    }));

  return (
    <>
      {enregistrer.error ? (
        <AlerteErreur
          titre={
            enregistrer.error.code === "VERSION_CONFLICT"
              ? "Un de ces bulletins a changé entre-temps. Rechargez la page pour repartir de sa dernière version."
              : enregistrer.error.message
          }
          details={enregistrer.error.details}
          requestId={enregistrer.error.requestId}
        />
      ) : null}
      <table className="w-full border-separate border-spacing-0 text-small">
        <caption className="sr-only">
          Conduite et application, {grille.class.display_name},{" "}
          {intitule(grille)}
        </caption>
        <thead>
          <tr>
            <th scope="col" className={EN_TETE}>
              Élève
            </th>
            <th scope="col" className={cn(EN_TETE, "w-1/4 min-w-28")}>
              Conduite
            </th>
            <th scope="col" className={cn(EN_TETE, "w-1/4 min-w-28")}>
              Application
            </th>
            <th
              scope="col"
              className={cn(EN_TETE, "hidden w-32 pl-4 md:table-cell")}
            >
              Bulletin
            </th>
          </tr>
        </thead>
        <tbody>
          {grille.items.map((ligne) => {
            const nom = ligne.student.display_name;
            const valeurs =
              (ligne.id ? saisies[ligne.id] : undefined) ?? valeursDe(ligne);
            const cellule = (
              champ: Champ,
              libelle: string,
              echelle: readonly Echelon[],
            ) =>
              ligne.editable ? (
                <Cellule
                  libelle={`${libelle} de ${nom}`}
                  valeur={valeurs[champ]}
                  echelle={echelle}
                  surChangement={(valeur) => modifier(ligne, champ, valeur)}
                />
              ) : (
                valeurs[champ] || <span className="text-texte-3">—</span>
              );
            return (
              <tr key={ligne.enrollment_id}>
                <th scope="row" className={cn(CASE, "text-left font-normal")}>
                  <span className="block font-medium break-words text-texte-1">
                    {nom}
                  </span>
                  <span className="block text-caption text-texte-2 tabular">
                    {ligne.student.matricule}
                  </span>
                </th>
                <td className={CASE}>
                  {cellule("conduct", "Conduite", grille.conduct_scale)}
                </td>
                <td className={CASE}>
                  {cellule(
                    "application",
                    "Application",
                    grille.application_scale,
                  )}
                </td>
                <td
                  className={cn(
                    CASE,
                    "hidden pl-4 text-texte-2 md:table-cell",
                  )}
                >
                  <span className="inline-flex items-center gap-1.5">
                    {ligne.id && !ligne.editable ? (
                      <Lock aria-hidden="true" className="size-3.5" />
                    ) : null}
                    {ligne.status
                      ? LIBELLES_STATUT[ligne.status]
                      : "Pas encore généré"}
                  </span>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <BarreActions
        resume={
          modifiees.length === 0
            ? "Rien à enregistrer"
            : `${pluriel(modifiees.length, "élève modifié", "élèves modifiés")}${relus ? " · un bulletin déjà relu devra l'être à nouveau" : ""}`
        }
      >
        <Button
          disabled={modifiees.length === 0}
          loading={enregistrer.isPending}
          loadingText="Enregistrement…"
          onClick={() => enregistrer.mutate()}
        >
          Enregistrer la classe
        </Button>
      </BarreActions>
    </>
  );
}

export function EcranConduite() {
  const { lire } = useFiltresUrl();
  const classe = lire("class_id");
  const demandee = lire("period_id");
  const annuel = !demandee || demandee === "annuel";
  const lecture = useLecture<GrilleConduite>(
    classe ? "/report-cards/appraisals" : null,
    { parametres: { class_id: classe, period_id: annuel ? undefined : demandee } },
  );
  const grille = lecture.data;
  const retour = `/enseignement/bulletins?${new URLSearchParams({
    ...(classe ? { class_id: classe } : {}),
    period_id: demandee || "annuel",
  })}`;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Conduite et application"
        precision={grille?.class.display_name}
        parent={{ href: retour, libelle: "Bulletins" }}
        contexte={grille ? [grille.year.name, intitule(grille)] : undefined}
      />
      {!classe ? (
        <EmptyState
          title="Choisissez d'abord une classe."
          description="Ouvrez cette grille depuis les bulletins de la classe."
          action={
            <Button asChild variant="secondary">
              <Link href="/enseignement/bulletins">Voir les bulletins</Link>
            </Button>
          }
        />
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="La grille n'a pas pu être chargée."
          chargement={<SkeletonTable rows={8} columns={3} />}
        >
          {(donnees) =>
            donnees.total === 0 ? (
              <EmptyState title="Aucun élève n'est inscrit dans cette classe." />
            ) : donnees.not_generated === donnees.total ? (
              <EmptyState
                title="Les bulletins de cette classe ne sont pas encore générés."
                description="La conduite et l'application s'écrivent sur les bulletins : elles se saisissent dès que la direction les a générés."
              />
            ) : (
              <>
                {donnees.not_generated > 0 ? (
                  <Alerte
                    titre={`${pluriel(donnees.not_generated, "élève n'a", "élèves n'ont")} pas encore de bulletin.`}
                  >
                    La direction doit régénérer la classe pour pouvoir compléter
                    leur ligne.
                  </Alerte>
                ) : null}
                <Grille
                  // Après l'enregistrement, on repart des versions du serveur.
                  key={donnees.items
                    .map((ligne) => `${ligne.id}:${ligne.version}`)
                    .join(" ")}
                  grille={donnees}
                />
              </>
            )
          }
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
