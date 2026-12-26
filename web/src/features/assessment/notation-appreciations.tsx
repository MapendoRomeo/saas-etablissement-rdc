"use client";

/** Échelle d'appréciations, remplacée en bloc et sans trou de 0 à 100 %. */

import * as React from "react";
import { Plus, X } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { enChamp, enDecimal } from "@/features/assessment/outils";
import type { Echelle } from "@/features/assessment/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDecimal, parseLocalizedNumber } from "@/lib/format";

/** Seuil de départ de chaque appréciation : la suivante en donne la fin. */
type Palier = { cle: number; debut: string; libelle: string };

const ECHELLE_PROPOSEE: [string, string][] = [
  ["0", "Insuffisant"],
  ["50", "Satisfaisant"],
  ["70", "Bien"],
  ["80", "Très bien"],
  ["90", "Excellent"],
];

let compteur = 0;
const palier = (debut: string, libelle: string): Palier => ({
  cle: ++compteur,
  debut,
  libelle,
});

/** Erreurs de l'échelle, par palier ; vide si elle peut être enregistrée. */
export function erreursEchelle(paliers: { debut: string; libelle: string }[]) {
  const erreurs = new Map<number, string>();
  paliers.forEach(({ debut, libelle }, index) => {
    const valeur = parseLocalizedNumber(debut);
    const precedent = parseLocalizedNumber(paliers[index - 1]?.debut ?? "");
    if (libelle.trim() === "") {
      erreurs.set(index, "Donnez un libellé.");
    } else if (index === 0) {
      return;
    } else if (valeur === null || valeur <= 0 || valeur >= 100) {
      erreurs.set(index, "Indiquez un pourcentage entre 0 et 100.");
    } else if (precedent !== null && valeur <= precedent) {
      erreurs.set(index, "Ce seuil doit dépasser le précédent.");
    }
  });
  return erreurs;
}

function Edition({
  echelle,
  surFin,
}: {
  echelle: Echelle;
  surFin: () => void;
}) {
  const [paliers, setPaliers] = React.useState<Palier[]>(() =>
    echelle.items.length > 0
      ? echelle.items.map((a) => palier(enChamp(a.min_percentage), a.label))
      : ECHELLE_PROPOSEE.map(([debut, libelle]) => palier(debut, libelle)),
  );
  const [verifie, setVerifie] = React.useState(false);
  const erreurs = erreursEchelle(paliers);
  const enregistrer = useEcriture<Palier[], Echelle>({
    methode: "PUT",
    chemin: "/assessment/appreciations",
    corps: (lignes) => ({
      version: echelle.version,
      items: lignes.map((ligne, index) => ({
        min_percentage: index === 0 ? "0" : enDecimal(ligne.debut),
        max_percentage: lignes[index + 1]
          ? enDecimal(lignes[index + 1]!.debut)
          : "100",
        label: ligne.libelle.trim(),
      })),
    }),
    invalide: ["/assessment"],
    succes: "Appréciations enregistrées.",
    apresSucces: surFin,
  });
  const changer = (cle: number, partie: Partial<Palier>) =>
    setPaliers((avant) =>
      avant.map((ligne) => (ligne.cle === cle ? { ...ligne, ...partie } : ligne)),
    );
  return (
    <form
      noValidate
      className="flex max-w-xl flex-col gap-4"
      onSubmit={(evenement) => {
        evenement.preventDefault();
        setVerifie(true);
        if (erreurs.size === 0) enregistrer.mutate(paliers);
      }}
    >
      <p className="text-small text-texte-2">
        {echelle.items.length === 0
          ? "Voici une échelle de départ : adaptez les seuils et les mots à votre règlement avant de l'enregistrer."
          : "Chaque appréciation commence à son seuil et s'arrête au suivant."}
      </p>
      {enregistrer.error ? (
        <AlerteErreur
          titre={enregistrer.error.message}
          details={enregistrer.error.details}
          requestId={enregistrer.error.requestId}
        />
      ) : null}
      <ol className="flex flex-col gap-3">
        {paliers.map((ligne, index) => {
          const erreur = verifie ? erreurs.get(index) : undefined;
          const idErreur = `appreciation-${ligne.cle}-erreur`;
          return (
            <li key={ligne.cle} className="flex flex-col gap-1">
              <div className="flex items-center gap-2 text-small">
                <span className="w-8 text-texte-2">Dès</span>
                <Input
                  className="w-20 text-right tabular"
                  inputMode="decimal"
                  aria-label={`Seuil de l'appréciation ${index + 1}, en pour cent`}
                  aria-invalid={erreur ? true : undefined}
                  aria-describedby={erreur ? idErreur : undefined}
                  value={index === 0 ? "0" : ligne.debut}
                  disabled={index === 0}
                  onChange={(e) => changer(ligne.cle, { debut: e.target.value })}
                />
                <span className="text-texte-2">%</span>
                <Input
                  className="min-w-0 flex-1"
                  aria-label={`Libellé de l'appréciation ${index + 1}`}
                  maxLength={100}
                  value={ligne.libelle}
                  onChange={(e) =>
                    changer(ligne.cle, { libelle: e.target.value })
                  }
                />
                <Button
                  type="button"
                  variant="ghost"
                  size="icone"
                  aria-label={`Retirer l'appréciation ${ligne.libelle || index + 1}`}
                  disabled={index === 0 || paliers.length <= 1}
                  onClick={() =>
                    setPaliers((avant) =>
                      avant.filter((autre) => autre.cle !== ligne.cle),
                    )
                  }
                >
                  <X aria-hidden="true" className="size-4.5" />
                </Button>
              </div>
              {erreur ? (
                <p
                  id={idErreur}
                  role="alert"
                  className="pl-10 text-caption text-danger"
                >
                  {erreur}
                </p>
              ) : null}
            </li>
          );
        })}
      </ol>
      <Button
        type="button"
        variant="ghost"
        className="self-start"
        onClick={() => setPaliers((avant) => [...avant, palier("", "")])}
      >
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter une appréciation
      </Button>
      <div className="flex justify-end gap-3">
        <Button type="button" variant="secondary" onClick={surFin}>
          Annuler
        </Button>
        <Button type="submit" size="lg" loading={enregistrer.isPending}>
          Enregistrer les appréciations
        </Button>
      </div>
    </form>
  );
}

/** Les paliers dessinés comme un escalier : large comme l'intervalle, plus haut à chaque marche. */
function Escalier({ paliers }: { paliers: Echelle["items"] }) {
  return (
    <ol aria-hidden="true" className="flex items-end gap-1">
      {paliers.map((a, rang) => (
        <li
          key={a.min_percentage}
          className="flex min-w-8 flex-col gap-1"
          style={{
            flexGrow: Number(a.max_percentage) - Number(a.min_percentage),
            flexBasis: 0,
          }}
        >
          <span
            className="flex origin-bottom animate-pousse items-end overflow-hidden rounded-md bg-lilas p-2.5 text-small font-semibold text-encre-lilas"
            style={{ height: `${44 + (rang * 76) / Math.max(1, paliers.length - 1)}px` }}
          >
            <span className="hidden truncate md:block">{a.label}</span>
          </span>
          <span className="text-caption text-texte-2 tabular">
            {formatDecimal(a.min_percentage)}
          </span>
        </li>
      ))}
    </ol>
  );
}

export function EcranAppreciations({ modifiable }: { modifiable: boolean }) {
  const lecture = useLecture<Echelle>("/assessment/appreciations");
  const [edition, setEdition] = React.useState(false);
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les appréciations n'ont pas pu être chargées."
    >
      {(echelle) => {
        if (edition) {
          return (
            <Edition
              // Une échelle modifiée ailleurs repart de sa nouvelle version.
              key={echelle.version}
              echelle={echelle}
              surFin={() => setEdition(false)}
            />
          );
        }
        const modifier = modifiable ? (
          <Button variant="secondary" onClick={() => setEdition(true)}>
            {echelle.items.length === 0
              ? "Définir les appréciations"
              : "Modifier"}
          </Button>
        ) : null;
        if (echelle.items.length === 0) {
          return (
            <EmptyState
              title="Aucune appréciation n'est définie."
              description="Elles traduisent un pourcentage en mots sur les bulletins et découpent la répartition des résultats. Elles sont facultatives."
              action={modifier ?? undefined}
            />
          );
        }
        return (
          <div className="flex max-w-3xl flex-col gap-5">
            {modifier ? (
              <div className="flex justify-end">{modifier}</div>
            ) : null}
            <Escalier paliers={echelle.items} />
            <Tableau
              legende="Échelle d'appréciations"
              lignes={echelle.items}
              cle={(a) => a.min_percentage}
              colonnes={[
                { cle: "label", titre: "Appréciation", rendu: (a) => a.label },
                {
                  cle: "intervalle",
                  titre: "Pourcentage",
                  alignement: "droite",
                  mobile: "valeur",
                  rendu: (a) =>
                    Number(a.max_percentage) === 100
                      ? `${formatDecimal(a.min_percentage)} à 100 %`
                      : `${formatDecimal(a.min_percentage)} à moins de ${formatDecimal(a.max_percentage)} %`,
                },
              ]}
            />
          </div>
        );
      }}
    </EtatLecture>
  );
}
