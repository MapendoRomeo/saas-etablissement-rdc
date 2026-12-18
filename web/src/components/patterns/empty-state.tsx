import * as React from "react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * État vide (guide frontend § B.12) : icône discrète, titre, description et
 * action facultative. À utiliser quand une liste ou un écran n'a aucune
 * donnée — jamais un tableau vide sans explication.
 */
export type EmptyStateProps = {
  title: string;
  description?: string;
  icon?: LucideIcon;
  action?: React.ReactNode;
  className?: string;
};

export function EmptyState({
  title,
  description,
  icon: Icon,
  action,
  className,
}: EmptyStateProps) {
  return (
    <div
      data-slot="empty-state"
      className={cn(
        "flex flex-col items-center justify-center gap-3 rounded-lg border border-dashed border-neutral-200 bg-surface px-6 py-10 text-center",
        className,
      )}
    >
      {Icon ? (
        <span className="inline-flex size-12 items-center justify-center rounded-full bg-neutral-100 text-neutral-700">
          <Icon aria-hidden="true" className="size-6" />
        </span>
      ) : null}
      <div className="flex max-w-md flex-col gap-1">
        <p className="text-title font-semibold text-neutral-950">{title}</p>
        {description ? (
          <p className="text-small text-neutral-700">{description}</p>
        ) : null}
      </div>
      {action ? <div className="mt-1">{action}</div> : null}
    </div>
  );
}
