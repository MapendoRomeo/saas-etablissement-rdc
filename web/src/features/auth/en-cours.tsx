import type { ReactNode } from "react";
import { Loader2 } from "lucide-react";

/** Attente courte : une phrase, à la place de ce qui va venir. */
export function EnCours({ children }: { children: ReactNode }) {
  return (
    <p
      role="status"
      className="flex min-h-13 items-center gap-3 text-small text-texte-2"
    >
      <Loader2 aria-hidden="true" className="size-5 animate-spin text-action" />
      {children}
    </p>
  );
}
