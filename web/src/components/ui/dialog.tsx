"use client";

import * as React from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Dialogue modal du design system (guide frontend § B.8).
 * Focus piégé par Radix et rendu par `useRetourFocus`, fermeture par Échap ou
 * bouton « Fermer » ; largeurs `sm` 400 px / `md` 560 px / `lg` 720 px.
 */
export const Dialog = DialogPrimitive.Root;
export const DialogTrigger = DialogPrimitive.Trigger;
export const DialogClose = DialogPrimitive.Close;
export const DialogPortal = DialogPrimitive.Portal;

/** Élément à retrouver en fermant : celui qui a le focus à l'ouverture. */
function declencheurCourant(): HTMLElement | null {
  const actif = document.activeElement;
  // Ouverte depuis un menu « … » : l'entrée disparaît, son bouton reste.
  const menu = actif?.closest("[role='menu']");
  const element = menu
    ? document.getElementById(menu.getAttribute("aria-labelledby") ?? "")
    : actif;
  return element instanceof HTMLElement && element !== document.body
    ? element
    : null;
}

/**
 * Rend le focus à l'élément qui a ouvert la fenêtre. Radix ne le rend qu'à un
 * `DialogTrigger` ; nos fenêtres s'ouvrent par un état, donc sans lui on
 * repartirait du haut de la page après chaque dialogue.
 *
 * À appeler dans un composant monté à l'ouverture (sous `Portal`).
 */
export function useRetourFocus(
  surFermeture?: (evenement: Event) => void,
): (evenement: Event) => void {
  // Lu au premier rendu : un champ `autoFocus` n'a pas encore pris le focus.
  const [declencheur] = React.useState(declencheurCourant);
  return (evenement) => {
    surFermeture?.(evenement);
    if (evenement.defaultPrevented || !declencheur) return;
    evenement.preventDefault();
    declencheur.focus();
    // Bouton disparu (ligne supprimée) ou inactif : le contenu, pas `<body>`.
    if (document.activeElement !== declencheur) {
      document.getElementById("contenu")?.focus({ preventScroll: true });
    }
  };
}

const CHAMPS = [
  "input:not([type='hidden'])",
  "select",
  "textarea",
  "[role='combobox']",
  "[role='checkbox']",
  "[role='switch']",
  "[role='radio']",
].join(", ");

/** Premier champ d'un formulaire ; dans un groupe, le choix déjà fait. */
function premierChamp(cadre: HTMLElement): HTMLElement | undefined {
  const champ = Array.from(cadre.querySelectorAll<HTMLElement>(CHAMPS)).find(
    (element) =>
      element.tabIndex >= 0 &&
      !element.matches(":disabled") &&
      !element.hasAttribute("readonly"),
  );
  return (
    champ
      ?.closest("[role='radiogroup']")
      ?.querySelector<HTMLElement>("input:checked") ?? champ
  );
}

/**
 * `Content` de Radix, avec le focus bien placé ; base de toutes nos fenêtres.
 * Un formulaire s'ouvre sur son premier champ. Sans champ, Radix prend le
 * premier bouton, ou le cadre lui-même avec `focusCadre`.
 */
export function ContenuModal({
  focusCadre = false,
  onOpenAutoFocus,
  onCloseAutoFocus,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Content> & {
  focusCadre?: boolean;
}) {
  const rendreFocus = useRetourFocus(onCloseAutoFocus);
  return (
    <DialogPrimitive.Content
      {...props}
      onOpenAutoFocus={(evenement) => {
        onOpenAutoFocus?.(evenement);
        const cadre = evenement.currentTarget;
        if (evenement.defaultPrevented || !(cadre instanceof HTMLElement)) return;
        const cible = premierChamp(cadre) ?? (focusCadre ? cadre : null);
        if (!cible) return;
        evenement.preventDefault();
        cible.focus();
      }}
      onCloseAutoFocus={rendreFocus}
    />
  );
}

/** Croix ronde du dialogue et de la feuille modale. */
export const CLASSES_FERMER =
  "inline-flex size-11 shrink-0 items-center justify-center rounded-full bg-structure text-texte-2 transition-colors hover:bg-survol hover:text-texte-1 md:size-9 pointer-coarse:size-11";

export function DialogOverlay({
  className,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Overlay>) {
  return (
    <DialogPrimitive.Overlay
      data-slot="dialog-overlay"
      className={cn(
        "fixed inset-0 z-50 bg-voile data-[state=closed]:animate-voile-sortie data-[state=open]:animate-voile",
        className,
      )}
      {...props}
    />
  );
}

/**
 * Centré à partir de 768 px ; en dessous, posé en bas, sous le pouce, détaché
 * des bords.
 */
export const CLASSES_DIALOGUE = [
  "fixed z-50 grid gap-5 overflow-y-auto overscroll-contain rounded-feuille bg-eleve p-6 text-texte-1 shadow-dialogue outline-none",
  "inset-x-2 bottom-2 max-h-[calc(100dvh-3rem)]",
  "md:inset-x-auto md:top-1/2 md:bottom-auto md:left-1/2 md:max-h-[calc(100dvh-4rem)] md:w-[calc(100vw-4rem)] md:-translate-x-1/2 md:-translate-y-1/2 md:p-8",
  "data-[state=closed]:animate-dialogue-sortie data-[state=open]:animate-dialogue",
].join(" ");

const dialogSizeClasses = {
  sm: "md:max-w-dialog-sm",
  md: "md:max-w-dialog-md",
  lg: "md:max-w-dialog-lg",
} as const;

export type DialogSize = keyof typeof dialogSizeClasses;

export type DialogContentProps = React.ComponentProps<
  typeof DialogPrimitive.Content
> & {
  size?: DialogSize;
  /** Masque le bouton de fermeture (dialogue bloquant). */
  hideCloseButton?: boolean;
};

export function DialogContent({
  className,
  children,
  size = "md",
  hideCloseButton = false,
  ...props
}: DialogContentProps) {
  return (
    <DialogPortal>
      <DialogOverlay />
      <ContenuModal
        data-slot="dialog-content"
        className={cn(
          CLASSES_DIALOGUE,
          dialogSizeClasses[size],
          className,
        )}
        {...props}
      >
        {children}
        {hideCloseButton ? null : (
          <DialogPrimitive.Close
            aria-label="Fermer"
            className={cn(
              CLASSES_FERMER,
              "absolute top-4 right-4 md:top-6 md:right-6",
            )}
          >
            <X aria-hidden="true" strokeWidth={1.9} className="size-4.5" />
          </DialogPrimitive.Close>
        )}
      </ContenuModal>
    </DialogPortal>
  );
}

export function DialogHeader({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="dialog-header"
      className={cn("flex flex-col gap-2 pr-12 text-left", className)}
      {...props}
    />
  );
}

export function DialogFooter({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="dialog-footer"
      className={cn(
        "flex flex-col-reverse gap-2 pt-1 md:flex-row md:justify-end",
        className,
      )}
      {...props}
    />
  );
}

export function DialogTitle({
  className,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Title>) {
  return (
    <DialogPrimitive.Title
      data-slot="dialog-title"
      className={cn("text-title font-semibold text-texte-1", className)}
      {...props}
    />
  );
}

export function DialogDescription({
  className,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Description>) {
  return (
    <DialogPrimitive.Description
      data-slot="dialog-description"
      className={cn("text-small text-texte-2", className)}
      {...props}
    />
  );
}
