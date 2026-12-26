"use client";

import * as React from "react";
import { CircleAlert } from "lucide-react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { FormField } from "@/components/patterns/form-field";

/**
 * Confirmation d'action sensible (guide frontend § B.8, UX § 10.3) :
 * titre à l'infinitif, portée et conséquences, boutons « Annuler »
 * (`secondary`) puis action (`primary` ou `destructive`). Pendant l'appel,
 * `loading` désactive les boutons et remplace le libellé par `loadingLabel`.
 * Pour une action irréversible, `confirmationText` impose la saisie exacte
 * du mot ou du nom de l'entité (ex. « PAYER »).
 *
 * Le parent garde la maîtrise de l'ouverture : il ferme le dialogue après
 * succès (`onOpenChange(false)`) et fournit `error` en cas d'échec, ce qui
 * laisse le dialogue ouvert avec le message.
 */
export type ConfirmDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: React.ReactNode;
  confirmLabel: string;
  cancelLabel?: string;
  variant?: "primary" | "destructive";
  loading?: boolean;
  loadingLabel?: string;
  /** Texte à saisir exactement pour activer la confirmation. */
  confirmationText?: string;
  confirmationLabel?: string;
  confirmationPlaceholder?: string;
  /** Erreur d'appel affichée dans le dialogue (le dialogue reste ouvert). */
  error?: string;
  onConfirm: () => void;
  className?: string;
};

export function ConfirmDialog(props: ConfirmDialogProps) {
  const { open, onOpenChange, onConfirm } = props;
  const inputId = React.useId();
  const [typedValue, setTypedValue] = React.useState("");
  const [previousOpen, setPreviousOpen] = React.useState(open);
  // À la fermeture, l'écran a déjà oublié sa cible : garder le dernier contenu
  // évite de lire « Encaisser 0 CDF ? » pendant l'animation de sortie.
  const [dernier, setDernier] = React.useState(props);
  if (open && dernier !== props) setDernier(props);
  const {
    title,
    description,
    confirmLabel,
    cancelLabel = "Annuler",
    variant = "primary",
    loading = false,
    loadingLabel,
    confirmationText,
    confirmationLabel,
    confirmationPlaceholder,
    error,
    className,
  } = open ? props : dernier;

  // Réinitialise la saisie à l'ouverture (motif React d'ajustement d'état).
  if (previousOpen !== open) {
    setPreviousOpen(open);
    if (open && typedValue !== "") {
      setTypedValue("");
    }
  }

  const requiresConfirmationText = Boolean(
    confirmationText && confirmationText.length > 0,
  );
  const confirmationMatches =
    !requiresConfirmationText || typedValue.trim() === confirmationText;
  const confirmDisabled = loading || !confirmationMatches;

  function handleOpenChange(nextOpen: boolean) {
    if (!nextOpen && props.loading) return;
    onOpenChange(nextOpen);
  }

  return (
    <AlertDialog open={open} onOpenChange={handleOpenChange}>
      <AlertDialogContent data-slot="confirm-dialog" className={className}>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="flex flex-col gap-2 text-small text-texte-2">
              {description}
            </div>
          </AlertDialogDescription>
        </AlertDialogHeader>

        {requiresConfirmationText ? (
          <FormField
            id={inputId}
            label={
              confirmationLabel ??
              `Saisissez « ${confirmationText} » pour confirmer`
            }
          >
            <Input
              value={typedValue}
              onChange={(event) => setTypedValue(event.target.value)}
              placeholder={confirmationPlaceholder}
              autoComplete="off"
              disabled={loading}
            />
          </FormField>
        ) : null}

        {error ? (
          <p
            role="alert"
            className="flex items-start gap-2.5 rounded-lg bg-danger-fond px-4 py-3 text-small text-danger"
          >
            <CircleAlert
              aria-hidden="true"
              className="mt-0.5 size-4 shrink-0"
            />
            <span>{error}</span>
          </p>
        ) : null}

        <AlertDialogFooter>
          <AlertDialogCancel asChild>
            <Button variant="secondary" disabled={loading}>
              {cancelLabel}
            </Button>
          </AlertDialogCancel>
          <AlertDialogAction asChild>
            <Button
              variant={variant}
              loading={loading}
              loadingText={loadingLabel}
              disabled={confirmDisabled}
              onClick={(event) => {
                // Le parent ferme le dialogue après succès (pas de fermeture
                // automatique pendant l'appel).
                event.preventDefault();
                onConfirm();
              }}
            >
              {confirmLabel}
            </Button>
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
