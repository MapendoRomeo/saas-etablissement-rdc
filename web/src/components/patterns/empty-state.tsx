import * as React from "react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * État vide (direction artistique § 8.8) : une phrase qui dit pourquoi, une
 * action qui dit la suite. Jamais un tableau vide sans explication.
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
        "mx-auto flex w-full max-w-96 flex-col items-center justify-center gap-4 py-14 text-center",
        className,
      )}
    >
      {Icon ? (
        // Une page blanche, hachurée : il reste à la remplir.
        <span
          aria-hidden="true"
          className="relative inline-flex size-16 items-center justify-center rounded-xl bg-toile text-encre-toile"
        >
          <span className="hachure absolute inset-0 rounded-xl opacity-20" />
          <Icon strokeWidth={1.6} className="relative size-7" />
        </span>
      ) : null}
      <div className="flex flex-col gap-1">
        <p className="text-title font-semibold text-balance text-texte-1">
          {title}
        </p>
        {description ? (
          <p className="text-small text-texte-2">{description}</p>
        ) : null}
      </div>
      {action ? <div className="mt-1">{action}</div> : null}
    </div>
  );
}
