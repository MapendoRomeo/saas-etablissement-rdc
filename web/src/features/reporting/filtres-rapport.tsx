"use client";

import * as React from "react";
import { MenuFiltre, type FiltreListe } from "@/components/patterns/liste";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { CodeRapport, Rapport } from "@/features/reporting/types";

/** Filtres de chaque rapport ; les dates passent avant les menus. */
export const FILTRES: Record<
  CodeRapport,
  { dates: boolean; menus: readonly string[] }
> = {
  enrollments: { dates: false, menus: ["class_id"] },
  attendance: { dates: true, menus: ["class_id"] },
  results: { dates: false, menus: ["period_id", "class_id"] },
  finance: {
    dates: true,
    menus: ["class_id", "payment_method_id", "currency"],
  },
  staff: { dates: false, menus: [] },
  payroll: {
    dates: true,
    menus: ["run_id", "status", "function", "employee_id"],
  },
};

/** États d'un cycle, avec les mots de la colonne « État ». */
const ETATS_CYCLE: Record<string, string> = {
  calculated: "À approuver",
  approved: "À verser",
  partially_paid: "Versement incomplet",
  paid: "Versé",
  closed: "Clôturé",
  cancelled: "Annulé",
  applied: "Annulation",
};

export function clesDe(rapport: CodeRapport): string[] {
  const { dates, menus } = FILTRES[rapport];
  return [...(dates ? ["from", "to"] : []), ...menus];
}

function menu(
  cle: string,
  options: Rapport["options"] | undefined,
): FiltreListe {
  const choix = (liste: { id: string; name: string }[] = []) =>
    liste.map(({ id, name }) => ({ valeur: id, libelle: name }));
  switch (cle) {
    case "period_id":
      return {
        cle,
        libelle: "Période",
        options: [
          ...choix(options?.periods),
          { valeur: "annual", libelle: "Année entière" },
        ],
      };
    case "payment_method_id":
      return {
        cle,
        libelle: "Mode",
        options: choix(options?.payment_methods),
      };
    case "run_id":
      return { cle, libelle: "Cycle", options: choix(options?.runs) };
    case "status":
      return {
        cle,
        libelle: "État",
        options: Object.entries(ETATS_CYCLE).map(([valeur, libelle]) => ({
          valeur,
          libelle,
        })),
      };
    case "function":
      return {
        cle,
        libelle: "Fonction",
        options: (options?.functions ?? []).map((nom) => ({
          valeur: nom,
          libelle: nom,
        })),
      };
    case "currency":
      return {
        cle,
        libelle: "Devise",
        options: [
          { valeur: "USD", libelle: "USD" },
          { valeur: "CDF", libelle: "CDF" },
        ],
      };
    default:
      return { cle, libelle: "Classe", options: choix(options?.classes) };
  }
}

/**
 * Date appliquée au départ du champ, ou dès qu'elle est complète : au clavier,
 * chaque chiffre produit une date provisoire (« 0002 »).
 */
function ChampDateFiltre({
  libelle,
  valeur,
  surChangement,
}: {
  libelle: string;
  valeur: string;
  surChangement: (valeur: string | null) => void;
}) {
  const id = React.useId();
  const [saisie, setSaisie] = React.useState(valeur);
  const [appliquee, setAppliquee] = React.useState(valeur);
  if (valeur !== appliquee) {
    setAppliquee(valeur);
    setSaisie(valeur);
  }
  const complete = saisie === "" || /^(19|20)\d{2}-/.test(saisie);
  return (
    <span className="inline-flex items-center gap-2">
      <label htmlFor={id} className="text-small text-texte-2">
        {libelle}
      </label>
      <Input
        id={id}
        type="date"
        className="w-40 rounded-full px-4"
        value={saisie}
        onChange={(evenement) => setSaisie(evenement.target.value)}
        onBlur={() => {
          if (complete && saisie !== valeur) surChangement(saisie || null);
        }}
        onKeyDown={(evenement) => {
          if (evenement.key === "Enter" && complete && saisie !== valeur) {
            surChangement(saisie || null);
          }
        }}
      />
    </span>
  );
}

type Employe = { id: string; name: string };

/** Des dizaines d'employés : on cherche un nom, on ne parcourt pas un menu. */
function FiltreEmploye({
  employes = [],
  valeur,
  surChangement,
}: {
  employes?: Employe[];
  valeur: string;
  surChangement: (valeur: string | null) => void;
}) {
  return (
    <SelecteurRecherche<Employe>
      aria-label="Employé"
      invite="Tous les employés"
      aucun="Aucun employé de ce nom dans les paies de l'année."
      options={employes}
      cleDe={({ id }) => id}
      libelleDe={({ name }) => name}
      valeur={employes.find(({ id }) => id === valeur) ?? null}
      surChangement={(choisi) => surChangement(choisi?.id ?? null)}
      className="w-full sm:w-60 [&_input]:rounded-full [&_input]:pl-4"
    />
  );
}

export function FiltresRapport({
  code,
  options,
  lire,
  modifier,
}: {
  code: CodeRapport;
  options: Rapport["options"] | undefined;
  lire: (cle: string) => string;
  modifier: (changements: Record<string, string | null>) => void;
}) {
  const { dates, menus } = FILTRES[code];
  const cles = clesDe(code);
  if (cles.length === 0) return null;
  const actif = cles.some((cle) => lire(cle) !== "");
  return (
    <div
      role="group"
      aria-label="Filtres du rapport"
      className="flex flex-wrap items-center gap-2"
    >
      {dates ? (
        <>
          <ChampDateFiltre
            libelle="Du"
            valeur={lire("from")}
            surChangement={(from) => modifier({ from })}
          />
          <ChampDateFiltre
            libelle="au"
            valeur={lire("to")}
            surChangement={(to) => modifier({ to })}
          />
        </>
      ) : null}
      {menus.map((cle) =>
        cle === "employee_id" ? (
          <FiltreEmploye
            key={cle}
            employes={options?.employees}
            valeur={lire(cle)}
            surChangement={(valeur) => modifier({ [cle]: valeur })}
          />
        ) : (
          <MenuFiltre
            key={cle}
            filtre={menu(cle, options)}
            valeur={lire(cle)}
            surChangement={(valeur) => modifier({ [cle]: valeur })}
          />
        ),
      )}
      {actif ? (
        <Button
          variant="ghost"
          onClick={() =>
            modifier(Object.fromEntries(cles.map((cle) => [cle, null])))
          }
        >
          Effacer
        </Button>
      ) : null}
    </div>
  );
}
