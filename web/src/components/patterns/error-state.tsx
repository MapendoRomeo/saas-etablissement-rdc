"use client";

import * as React from "react";
import { Check, CircleAlert, Copy, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/**
 * État d'erreur persistant (guide frontend § B.10, § B.12, UX § 12.2) :
 * message générique, référence `request_id` copiable et action « Réessayer ».
 * Ne s'auto-masque jamais ; les erreurs réseau offrent en plus le recours aux
 * données en cache côté écran appelant.
 */
export type ErrorStateProps = {
  title?: string;
  description?: string;
  requestId?: string;
  onRetry?: () => void;
  retryLabel?: string;
  className?: string;
};

export function ErrorState({
  title = "L'action n'a pas pu aboutir.",
  description = "Réessayez. Si le problème persiste, communiquez la référence suivante à votre support.",
  requestId,
  onRetry,
  retryLabel = "Réessayer",
  className,
}: ErrorStateProps) {
  const [copied, setCopied] = React.useState(false);

  async function copyRequestId() {
    if (!requestId) return;
    try {
      await navigator.clipboard.writeText(requestId);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div
      role="alert"
      data-slot="error-state"
      className={cn(
        "flex flex-wrap items-center gap-x-6 gap-y-4 rounded-lg bg-danger-fond p-4 text-texte-1 md:p-5",
        className,
      )}
    >
      <div className="flex min-w-0 flex-1 basis-72 items-start gap-4">
        <span
          aria-hidden="true"
          className="inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-fond text-danger"
        >
          <CircleAlert strokeWidth={1.9} className="size-5" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <p className="text-small font-semibold text-texte-1">{title}</p>
          <p className="text-small text-texte-2">{description}</p>
          {requestId ? (
            <div className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1">
              <span className="text-caption text-texte-2">Référence :</span>
              <code className="font-mono text-caption break-all text-texte-1">
                {requestId}
              </code>
              <Button
                variant="ghost"
                size="sm"
                onClick={copyRequestId}
                aria-live="polite"
              >
                {copied ? (
                  <Check aria-hidden="true" className="size-4" />
                ) : (
                  <Copy aria-hidden="true" className="size-4" />
                )}
                {copied ? "Référence copiée" : "Copier la référence"}
              </Button>
            </div>
          ) : null}
        </div>
      </div>
      {onRetry ? (
        <Button
          variant="secondary"
          className="bg-fond hover:bg-survol"
          onClick={onRetry}
        >
          <RotateCcw aria-hidden="true" className="size-4" />
          {retryLabel}
        </Button>
      ) : null}
    </div>
  );
}
