"use client";

import * as React from "react";
import { PastilleGlissante } from "@/components/patterns/pastille-glissante";
import type { StatusTone } from "@/components/patterns/status-badge";
import { cn } from "@/lib/utils";

export type SegmentChoix = {
  valeur: string;
  libelle: string;
  /** Affiché au téléphone à la place du libellé (« P » pour « Présent »). */
  court?: string;
  /** Teinte du segment choisi ; neutre par défaut. */
  ton?: StatusTone;
};

const TONS: Record<StatusTone, string> = {
  success: "has-checked:bg-succes-fond has-checked:text-succes",
  warning: "has-checked:bg-alerte-fond has-checked:text-alerte",
  danger: "has-checked:bg-danger-fond has-checked:text-danger",
  info: "has-checked:bg-info-fond has-checked:text-info",
  neutral: "has-checked:bg-selection has-checked:text-texte-1",
};

/* Choix sans état : la pastille glisse dessous. Un choix d'état (présence), fait
 * des dizaines de fois à la suite, change au contraire sans mouvement. */
const TEXTE_POSE = "has-checked:text-texte-1";

const etatsDe = (segments: readonly SegmentChoix[]) =>
  segments.some(({ ton }) => ton !== undefined);

export type ChoixSegmenteProps = {
  /** Nomme le groupe, ex. « Présence de KABEYA Ruth ». */
  libelle: string;
  /** Cinq au plus, libellés courts. */
  segments: readonly SegmentChoix[];
  valeur: string | null;
  surChangement: (valeur: string) => void;
  desactive?: boolean;
  /** Nom des boutons radio ; propre à ce groupe par défaut. */
  nom?: string;
  /** Appelé quand le focus quitte le groupe, pas d'un segment à l'autre. */
  onBlur?: () => void;
  onKeyDown?: React.KeyboardEventHandler<HTMLDivElement>;
  className?: string;
} & Pick<
  React.ComponentProps<"div">,
  "id" | "ref" | "aria-invalid" | "aria-describedby" | "aria-required"
>;

/**
 * Choix unique parmi quelques options visibles. Boutons radio natifs : flèches,
 * annonce et formulaire fonctionnent sans code ; rien n'est présélectionné si
 * `valeur` est `null`.
 */
export function ChoixSegmente({
  libelle,
  segments,
  valeur,
  surChangement,
  desactive = false,
  nom,
  onBlur,
  onKeyDown,
  className,
  ...groupe
}: ChoixSegmenteProps) {
  const nomPropre = React.useId();
  const etats = etatsDe(segments);
  return (
    <div
      {...groupe}
      role="radiogroup"
      aria-label={libelle}
      onBlur={(evenement) => {
        if (!evenement.currentTarget.contains(evenement.relatedTarget)) {
          onBlur?.();
        }
      }}
      onKeyDown={onKeyDown}
      className={cn(
        "relative inline-flex rounded-full bg-structure p-1 inset-ring inset-ring-separateur aria-invalid:inset-ring-2 aria-invalid:inset-ring-danger",
        className,
      )}
    >
      {etats ? null : (
        <PastilleGlissante
          selecteur="label:has(:checked)"
          cle={valeur}
          className="bg-fond shadow-posee"
        />
      )}
      {segments.map((segment) => (
        <label
          key={segment.valeur}
          className={cn(
            "relative inline-flex h-11 min-w-11 cursor-pointer items-center justify-center rounded-full px-3.5 text-small font-medium text-texte-2 select-none hover:text-texte-1 has-checked:font-semibold has-focus-visible:outline-3 has-focus-visible:outline-offset-1 has-focus-visible:outline-action md:h-8 pointer-coarse:h-11",
            etats ? TONS[segment.ton ?? "neutral"] : TEXTE_POSE,
            desactive &&
              "cursor-default not-has-checked:text-texte-3 hover:not-has-checked:text-texte-3",
          )}
        >
          <input
            type="radio"
            name={nom ?? nomPropre}
            value={segment.valeur}
            checked={segment.valeur === valeur}
            disabled={desactive}
            onChange={() => surChangement(segment.valeur)}
            className="sr-only"
            aria-label={segment.libelle}
          />
          {segment.court ? (
            <>
              <span aria-hidden="true" className="md:hidden">
                {segment.court}
              </span>
              <span aria-hidden="true" className="hidden md:inline">
                {segment.libelle}
              </span>
            </>
          ) : (
            <span aria-hidden="true">{segment.libelle}</span>
          )}
        </label>
      ))}
    </div>
  );
}
