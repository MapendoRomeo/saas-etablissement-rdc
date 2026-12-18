"use client";

import * as React from "react";
import {
  CircleAlert,
  CircleCheck,
  Info,
  Loader2,
  TriangleAlert,
} from "lucide-react";
import { Toaster as Sonner, toast, type ToasterProps } from "sonner";

/**
 * Notifications toast du design system (guide frontend § B.10) :
 * bas droite, `aria-live="polite"`, disparition après 5 s, fermeture manuelle
 * possible. Les erreurs persistantes ne passent pas par un toast éphémère :
 * utiliser `ErrorState` (référence `request_id` copiable).
 */
const toasterTokenStyle = {
  "--normal-bg": "var(--color-surface)",
  "--normal-bg-hover": "var(--color-neutral-50)",
  "--normal-border": "var(--color-neutral-200)",
  "--normal-border-hover": "var(--color-neutral-500)",
  "--normal-text": "var(--color-neutral-950)",
  "--success-bg": "var(--color-success-bg)",
  "--success-border": "var(--color-success-600)",
  "--success-text": "var(--color-success-600)",
  "--error-bg": "var(--color-danger-bg)",
  "--error-border": "var(--color-danger-600)",
  "--error-text": "var(--color-danger-600)",
  "--warning-bg": "var(--color-warning-bg)",
  "--warning-border": "var(--color-warning-600)",
  "--warning-text": "var(--color-warning-600)",
  "--info-bg": "var(--color-info-bg)",
  "--info-border": "var(--color-info-600)",
  "--info-text": "var(--color-info-600)",
  "--border-radius": "var(--radius-lg)",
} as React.CSSProperties;

export function Toaster({
  className,
  toastOptions,
  style,
  ...props
}: ToasterProps) {
  return (
    <Sonner
      theme="light"
      position="bottom-right"
      duration={5000}
      closeButton
      className={className}
      style={{ ...toasterTokenStyle, ...style }}
      toastOptions={{
        closeButtonAriaLabel: "Fermer la notification",
        ...toastOptions,
        classNames: {
          toast:
            "rounded-lg border-neutral-200 bg-surface text-small text-neutral-950 shadow-elevation-2",
          title: "text-small font-medium text-neutral-950",
          description: "text-caption text-neutral-700",
          actionButton:
            "rounded-sm bg-brand-700 px-3 py-1.5 text-caption font-medium text-surface hover:bg-brand-600",
          cancelButton:
            "rounded-sm border border-neutral-200 bg-surface px-3 py-1.5 text-caption font-medium text-neutral-950 hover:bg-neutral-50",
          closeButton:
            "border-neutral-200 bg-surface text-neutral-700 hover:bg-neutral-100 hover:text-neutral-950",
          ...toastOptions?.classNames,
        },
      }}
      icons={{
        success: (
          <CircleCheck aria-hidden="true" className="size-5 text-success-600" />
        ),
        error: (
          <CircleAlert aria-hidden="true" className="size-5 text-danger-600" />
        ),
        warning: (
          <TriangleAlert
            aria-hidden="true"
            className="size-5 text-warning-600"
          />
        ),
        info: <Info aria-hidden="true" className="size-5 text-info-600" />,
        loading: (
          <Loader2
            aria-hidden="true"
            className="size-5 animate-spin text-neutral-700"
          />
        ),
      }}
      {...props}
    />
  );
}

export { toast };
