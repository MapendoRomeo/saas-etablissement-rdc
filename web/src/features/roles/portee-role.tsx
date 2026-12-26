"use client";

/**
 * Où vaut un rôle (FR-IAM-008, UX-IAM-06) : toute l'école, ou autant de classes, de
 * niveaux et de campus qu'il faut. Le même champ sert à attribuer un rôle, à changer sa
 * portée et à inviter.
 */

import * as React from "react";
import { CircleAlert } from "lucide-react";
import { Checkbox } from "@/components/ui/checkbox";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import type { Structure } from "@/features/academic/types";
import { ChoixCible, PorteeNommee, PucesCibles } from "@/features/roles/cibles";
import type { OptionRole } from "@/features/roles/options-role";
import { useLecture } from "@/lib/api/requetes";
import {
  LIBELLES_TYPE_PORTEE,
  clePortee,
  type PorteeRole,
  type TypePortee,
} from "@/lib/roles/portee";
import { usePermissions } from "@/lib/session";

export type SaisiePortee = {
  /** `null` tant que la question est sans réponse. */
  partout: boolean | null;
  cibles: PorteeRole[];
};

const PARTOUT: SaisiePortee = { partout: true, cibles: [] };
const A_CHOISIR: SaisiePortee = { partout: null, cibles: [] };

/** Du plus courant au plus rare ; « École » a son propre choix. */
const TYPES_CHOISIS: TypePortee[] = [
  "class",
  "education_level",
  "grade",
  "section",
  "campus",
];

const INVITES: Record<TypePortee, string> = {
  school: "",
  class: "Ajouter une classe…",
  education_level: "Ajouter un niveau…",
  grade: "Ajouter un grade…",
  section: "Ajouter une section…",
  campus: "Ajouter un campus…",
};

/** Droits qui valent pour l'école entière : un rôle limité ne les ouvre pas. */
const DROITS_ECOLE_ENTIERE = [
  "user.read",
  "employee.read",
  "tenant.settings.read",
  "audit.read",
];

/** Portée d'une attribution existante, prête à être changée. */
export function saisieDepuis(scopes: PorteeRole[]): SaisiePortee {
  return scopes.length === 0 || scopes.some(({ type }) => type === "school")
    ? PARTOUT
    : { partout: false, cibles: scopes };
}

/** Cibles envoyées à l'API ; « toute l'école » se dit si le rôle demande une portée. */
export function ciblesDe(role: OptionRole, saisie: SaisiePortee): PorteeRole[] {
  if (!saisie.partout) return saisie.cibles;
  return role.porteeDemandee ? [{ type: "school", id: null }] : [];
}

export function erreurPortee({
  partout,
  cibles,
}: SaisiePortee): string | undefined {
  if (partout === null) return "Dites où vaut ce rôle.";
  return !partout && cibles.length === 0
    ? "Choisissez au moins une classe, un niveau ou un campus."
    : undefined;
}

/**
 * Ce qu'on propose avant tout choix. Le directeur dirige le fondamental : là où il y a
 * aussi un secondaire, ses niveaux sont déjà choisis.
 */
export function usePorteeProposee(
  roles: readonly (OptionRole | null)[],
): (role: OptionRole | null) => SaisiePortee {
  const { peut } = usePermissions();
  const structure = useLecture<Structure>(
    roles.some((role) => role?.niveauxProposes.length) &&
      peut("academic.class.read")
      ? "/academics/structure"
      : null,
    { fraicheur: 5 * 60_000 },
  );
  return (role) => {
    if (!role) return PARTOUT;
    if (role.porteeDemandee) return A_CHOISIR;
    if (role.portees.length > 0) {
      return { partout: false, cibles: role.portees };
    }
    const niveaux = structure.data?.levels ?? [];
    const siens = niveaux.filter(({ code }) =>
      role.niveauxProposes.includes(code),
    );
    if (siens.length === 0 || siens.length === niveaux.length) return PARTOUT;
    return {
      partout: false,
      cibles: siens.map(({ id }) => ({ type: "education_level", id })),
    };
  };
}

/** Cibles d'un rôle personnalisé limité : on ne donne pas plus qu'il ne couvre. */
function CiblesDuRole({
  id,
  role,
  cibles,
  surChangement,
}: {
  id: string;
  role: OptionRole;
  cibles: PorteeRole[];
  surChangement: (cibles: PorteeRole[]) => void;
}) {
  const choisies = new Set(cibles.map(clePortee));
  return (
    <ul className="flex flex-col gap-2">
      {role.portees.map((portee) => {
        const cle = clePortee(portee);
        return (
          <li key={cle} className="flex items-start gap-3">
            <Checkbox
              id={`${id}-${cle}`}
              checked={choisies.has(cle)}
              onCheckedChange={(coche) =>
                surChangement(
                  role.portees.filter((autre) =>
                    clePortee(autre) === cle
                      ? coche === true
                      : choisies.has(clePortee(autre)),
                  ),
                )
              }
            />
            <label
              htmlFor={`${id}-${cle}`}
              className="text-small font-medium text-texte-1"
            >
              <PorteeNommee scopes={[portee]} />
            </label>
          </li>
        );
      })}
    </ul>
  );
}

function CiblesLibres({
  id,
  cibles,
  surChangement,
}: {
  id: string;
  cibles: PorteeRole[];
  surChangement: (cibles: PorteeRole[]) => void;
}) {
  const [type, setType] = React.useState<TypePortee>(
    cibles[0]?.type ?? "class",
  );
  return (
    <div className="flex flex-col gap-3 pl-8.5 max-sm:pl-0">
      <PucesCibles
        cibles={cibles}
        surRetrait={(retiree) =>
          surChangement(
            cibles.filter((cible) => clePortee(cible) !== clePortee(retiree)),
          )
        }
      />
      <div className="grid gap-2 sm:grid-cols-[9rem_minmax(0,1fr)]">
        <Select
          value={type}
          onValueChange={(valeur) => setType(valeur as TypePortee)}
        >
          <SelectTrigger aria-label="Type de cible">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {TYPES_CHOISIS.map((choix) => (
              <SelectItem key={choix} value={choix}>
                {LIBELLES_TYPE_PORTEE[choix]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <ChoixCible
          key={type}
          id={`${id}-cible`}
          aria-label={INVITES[type].replace("…", "")}
          type={type}
          valeur={null}
          invite={INVITES[type]}
          exclues={cibles}
          surChangement={(cible) => {
            if (cible) surChangement([...cibles, { type, id: cible }]);
          }}
        />
      </div>
    </div>
  );
}

export function ChampPortee({
  id,
  role,
  valeur,
  surChangement,
  erreur,
}: {
  id: string;
  role: OptionRole;
  valeur: SaisiePortee;
  surChangement: (valeur: SaisiePortee) => void;
  erreur?: string;
}) {
  const choix = [
    { valeur: "ecole", libelle: "Dans toute l'école" },
    { valeur: "partie", libelle: "Dans certaines classes, niveaux ou campus" },
  ];
  const changerCibles = (cibles: PorteeRole[]) =>
    surChangement({ partout: false, cibles });
  const perdUneVue =
    valeur.partout === false &&
    role.permissions.some((code) => DROITS_ECOLE_ENTIERE.includes(code));
  return (
    <fieldset
      id={id}
      tabIndex={-1}
      aria-describedby={erreur ? `${id}-erreur` : undefined}
      className="flex min-w-0 flex-col gap-3"
    >
      <legend className="mb-3 text-small font-semibold text-texte-1">
        Où vaut ce rôle ?
      </legend>
      {role.portees.length > 0 ? (
        <CiblesDuRole
          id={id}
          role={role}
          cibles={valeur.cibles}
          surChangement={changerCibles}
        />
      ) : (
        <>
          <RadioGroup
            aria-label="Où vaut ce rôle ?"
            aria-invalid={erreur ? true : undefined}
            value={
              valeur.partout === null ? "" : valeur.partout ? "ecole" : "partie"
            }
            onValueChange={(suivant) =>
              surChangement({ ...valeur, partout: suivant === "ecole" })
            }
          >
            {choix.map((option) => (
              <div key={option.valeur} className="flex items-center gap-3">
                <RadioGroupItem
                  id={`${id}-${option.valeur}`}
                  value={option.valeur}
                />
                <label
                  htmlFor={`${id}-${option.valeur}`}
                  className="cursor-pointer text-small font-medium text-texte-1"
                >
                  {option.libelle}
                </label>
              </div>
            ))}
          </RadioGroup>
          {valeur.partout === false ? (
            <CiblesLibres
              id={id}
              cibles={valeur.cibles}
              surChangement={changerCibles}
            />
          ) : null}
        </>
      )}
      {perdUneVue ? (
        <p className="text-caption text-texte-2">
          Ainsi limité, ce rôle n&apos;ouvre ni les comptes, ni le personnel, ni
          les réglages : ils valent pour toute l&apos;école.
        </p>
      ) : null}
      {erreur ? (
        <p
          id={`${id}-erreur`}
          role="alert"
          className="flex items-start gap-1.5 text-caption text-danger"
        >
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          <span>{erreur}</span>
        </p>
      ) : null}
    </fieldset>
  );
}
