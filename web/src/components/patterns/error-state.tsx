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
        "flex flex-col gap-3 rounded-lg border border-danger-600 bg-danger-bg px-4 py-4 text-neutral-950",
        className,
      )}
    >
      <div className="flex items-start gap-3">
        <CircleAlert
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-danger-600"
        />
        <div className="flex flex-1 flex-col gap-1">
          <p className="text-small font-semibold text-neutral-950">{title}</p>
          <p className="text-small text-neutral-700">{description}</p>
          {requestId ? (
            <div className="mt-1 flex flex-wrap items-center gap-2">
              <span className="text-caption text-neutral-700">Référence :</span>
              <code className="rounded-sm bg-surface px-2 py-1 font-mono text-caption text-neutral-950">
                {requestId}
              </code>
              <Button
                variant="secondary"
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
        <div className="flex justify-end">
          <Button variant="secondary" size="sm" onClick={onRetry}>
            <RotateCcw aria-hidden="true" className="size-4" />
            {retryLabel}
          </Button>
        </div>
      ) : null}
    </div>
  );
}
