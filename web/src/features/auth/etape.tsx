"use client";

import type { ReactNode } from "react";
import { usePathname } from "next/navigation";

/**
 * Next garde en mémoire les écrans quittés (`cacheComponents`). Sans cette clé,
 * revenir à « Mot de passe oublié » montrerait encore « Demande envoyée. »
 */
export function Etape({ children }: { children: ReactNode }) {
  return (
    <div key={usePathname()} className="animate-page">
      {children}
    </div>
  );
}
