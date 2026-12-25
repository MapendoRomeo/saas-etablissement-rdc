"use client";

import * as React from "react";
import {
  FormField,
  type FieldControlProps,
} from "@/components/patterns/form-field";
import { Input } from "@/components/ui/input";
import { CLASSES_CHAMP } from "@/features/auth/bouton-etape";
import { passwordStrength, type PasswordStrength } from "@/lib/password-policy";
import { cn } from "@/lib/utils";

const FORCES: Record<
  PasswordStrength,
  { libelle: string; crans: number; texte: string; fond: string }
> = {
  faible: { libelle: "Faible", crans: 1, texte: "text-danger", fond: "bg-danger" },
  moyenne: { libelle: "Moyenne", crans: 2, texte: "text-alerte", fond: "bg-alerte" },
  forte: { libelle: "Forte", crans: 3, texte: "text-succes", fond: "bg-succes" },
};

/** Trois crans : pleins quand ils sont acquis, hachurés quand il en reste. */
function ForceMotDePasse({ force }: { force: PasswordStrength }) {
  const { libelle, crans, texte, fond } = FORCES[force];
  return (
    <div className="flex items-center gap-3">
      <span aria-hidden="true" className="flex flex-1 gap-1.5">
        {[1, 2, 3].map((cran) => (
          <span
            key={cran}
            className={cn(
              "h-2 flex-1 rounded-full",
              cran <= crans ? fond : "hachure text-bordure-champ/45",
            )}
          />
        ))}
      </span>
      <p className="text-caption text-texte-2">
        Force du mot de passe :{" "}
        <span className={cn("font-semibold", texte)}>{libelle}</span>
      </p>
    </div>
  );
}

export type ChampMotDePasseProps = {
  id: string;
  label: string;
  valeur: string;
  onChange: (valeur: string) => void;
  autoComplete: "current-password" | "new-password";
  aide?: string;
  erreur?: string;
  disabled: boolean;
  /** Nouveau mot de passe : montre sa force pendant la saisie. */
  avecForce?: boolean;
};

/** Mot de passe, avec « Afficher » dans le champ, au bout de la saisie. */
export function ChampMotDePasse({
  id,
  label,
  valeur,
  onChange,
  autoComplete,
  aide,
  erreur,
  disabled,
  avecForce = false,
}: ChampMotDePasseProps) {
  const [visible, setVisible] = React.useState(false);
  const force = avecForce ? passwordStrength(valeur) : null;
  return (
    <FormField id={id} label={label} required help={aide} error={erreur}>
      {(controlProps: FieldControlProps) => (
        <div className="flex flex-col gap-2.5">
          <div className="relative">
            <Input
              {...controlProps}
              type={visible ? "text" : "password"}
              name={id}
              autoComplete={autoComplete}
              autoCapitalize="none"
              spellCheck={false}
              value={valeur}
              onChange={(event) => onChange(event.target.value)}
              disabled={disabled}
              className={cn(CLASSES_CHAMP, "pr-27")}
            />
            <button
              type="button"
              aria-pressed={visible}
              aria-controls={id}
              aria-label={visible ? "Masquer le mot de passe" : "Afficher le mot de passe"}
              onClick={() => setVisible((actuelle) => !actuelle)}
              disabled={disabled}
              className="absolute inset-y-1 right-1 inline-flex min-w-11 items-center rounded-sm px-3.5 text-small font-semibold text-action transition-colors hover:bg-survol disabled:text-texte-2"
            >
              {visible ? "Masquer" : "Afficher"}
            </button>
          </div>
          {force ? <ForceMotDePasse force={force} /> : null}
        </div>
      )}
    </FormField>
  );
}
