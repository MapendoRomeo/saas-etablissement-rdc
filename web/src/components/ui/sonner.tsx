"use client";

import * as React from "react";
import { Loader2 } from "lucide-react";
import { Toaster as Sonner, toast, type ToasterProps } from "sonner";
import { cn } from "@/lib/utils";

/**
 * Notification brève (guide frontend § B.10) : une capsule à l'encre, en bas au
 * centre, annoncée poliment, qui disparaît après 4 s ou d'un clic. Une erreur
 * qui demande une action ne passe pas par ici : utiliser `ErrorState`
 * (référence `request_id` copiable).
 */
const TOKENS = {
  "--width": "460px",
  "--normal-bg": "var(--encre)",
  "--normal-bg-hover": "var(--encre)",
  "--normal-border": "transparent",
  "--normal-border-hover": "transparent",
  "--normal-text": "var(--sur-encre)",
  // Une ligne donne une capsule ; plusieurs, des coins très ronds.
  "--border-radius": "var(--rayon-notification)",
  fontFamily: "inherit",
} as React.CSSProperties;

/* La bibliothèque retire le contour de focus. Autour de la capsule, il est posé
 * sur la page ; dedans, sur l'encre, où la sarcelle ne donnerait que 2,1 pour 1. */
const FOCUS_CAPSULE = "focus-visible:outline-3! focus-visible:outline-action!";
const FOCUS_BOUTON = "focus-visible:outline-3! focus-visible:outline-sur-encre!";

/** Pastille d'état ; son signe se trace à l'arrivée. */
function Signe({ className, trace }: { className: string; trace: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex size-6 items-center justify-center rounded-full",
        className,
      )}
    >
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
        className="size-4"
      >
        <path
          d={trace}
          pathLength="1"
          strokeDasharray="1"
          className="animate-coche"
        />
      </svg>
    </span>
  );
}

const EXCLAMATION = "M12 6v7.5M12 18v.01";

export function Toaster({
  className,
  toastOptions,
  style,
  ...props
}: ToasterProps) {
  return (
    <Sonner
      position="bottom-center"
      duration={4000}
      closeButton
      offset={24}
      // Au téléphone, au-dessus de la barre d'actions d'une grille de saisie.
      mobileOffset={{ bottom: 92, left: 12, right: 12 }}
      className={className}
      style={{ ...TOKENS, ...style }}
      toastOptions={{
        closeButtonAriaLabel: "Fermer la notification",
        ...toastOptions,
        classNames: {
          toast: `${FOCUS_CAPSULE} inset-x-0! mx-auto! w-fit! max-w-full! min-h-13 gap-3! py-3! pr-3! pl-3.5! text-small! shadow-menu!`,
          icon: "m-0! size-6!",
          title: "text-small font-semibold!",
          description: "text-caption text-sur-encre! opacity-80",
          actionButton: `${FOCUS_BOUTON} h-8! rounded-full! bg-sur-encre! px-3.5! text-small! font-semibold! text-encre! hover:opacity-90`,
          cancelButton: `${FOCUS_BOUTON} h-8! rounded-full! bg-sur-encre/15! px-3.5! text-small! font-semibold! text-sur-encre! hover:bg-sur-encre/25!`,
          closeButton: `${FOCUS_BOUTON} static! order-last! size-8! shrink-0 transform-none! border-0! bg-transparent! text-sur-encre! opacity-70 hover:bg-sur-encre/15! hover:opacity-100 focus-visible:opacity-100`,
          ...toastOptions?.classNames,
        },
      }}
      icons={{
        success: (
          <Signe
            className="bg-succes-fond text-succes"
            trace="M5.5 12.5l4.3 4.3L18.5 8"
          />
        ),
        error: (
          <Signe className="bg-danger-fond text-danger" trace={EXCLAMATION} />
        ),
        warning: (
          <Signe className="bg-alerte-fond text-alerte" trace={EXCLAMATION} />
        ),
        info: (
          <Signe
            className="bg-info-fond text-info"
            trace="M12 6v.01M12 10.5V18"
          />
        ),
        loading: (
          <Loader2 aria-hidden="true" className="size-5 animate-spin" />
        ),
      }}
      {...props}
    />
  );
}

export { toast };
