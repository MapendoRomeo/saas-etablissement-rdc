import type { ReactNode } from "react";
import { Button, type ButtonProps } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/** Bouton pleine largeur des écrans hors session. */
export const CLASSES_BOUTON =
  "h-13 w-full text-body md:h-13 pointer-coarse:h-13";

/** Champ de saisie de même hauteur que le bouton. */
export const CLASSES_CHAMP = "h-13 px-4 md:h-13 pointer-coarse:h-13";

/** Coche qui se trace. */
export function Coche({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      focusable="false"
      className={cn("size-5", className)}
    >
      <path
        d="M4.5 12.8l4.8 4.7L19.5 7"
        pathLength={1}
        strokeDasharray={1}
        stroke="currentColor"
        strokeWidth={2.6}
        strokeLinecap="round"
        strokeLinejoin="round"
        className="animate-coche"
      />
    </svg>
  );
}

/**
 * L'unique bouton plein de l'étape. Une fois `fait`, la coche se trace pendant
 * que la page suivante se charge : aucune attente ajoutée.
 */
export function BoutonEtape({
  fait = false,
  libelleFait,
  className,
  children,
  ...props
}: Omit<ButtonProps, "asChild" | "variant" | "size"> & {
  fait?: boolean;
  libelleFait?: ReactNode;
}) {
  const classes = cn(CLASSES_BOUTON, "disabled:opacity-100", className);
  if (fait) {
    return (
      <Button {...props} loading={false} disabled className={classes}>
        <Coche />
        <span role="status">{libelleFait}</span>
      </Button>
    );
  }
  return (
    <Button {...props} className={classes}>
      {children}
    </Button>
  );
}
