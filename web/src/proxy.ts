/**
 * Passage obligé des requêtes, avant toute page ou route :
 * - refuse les mutations `/api/*` d'une autre origine (CSRF), en un seul
 *   endroit pour tous les relais, en plus de `SameSite=Lax` ;
 * - pose la politique de sécurité du contenu sur les pages.
 */

import { NextResponse, type NextRequest } from "next/server";
import { estMemeOrigine } from "@/lib/auth/origine";

const SANS_EFFET = new Set(["GET", "HEAD", "OPTIONS"]);

/** Origine du stockage de fichiers, où le navigateur dépose les documents. */
function origineStockage(): string {
  const adresse = process.env.STORAGE_PUBLIC_URL?.trim();
  if (!adresse) return "";
  try {
    return ` ${new URL(adresse).origin}`;
  } catch {
    return "";
  }
}

/**
 * `'unsafe-inline'` reste nécessaire aux scripts : Next insère les données de
 * page dans le HTML et un nonce imposerait un rendu par requête, incompatible
 * avec les pages statiques. Les autres directives bornent ce qu'un script
 * injecté pourrait joindre.
 */
export function politiqueContenu(developpement: boolean): string {
  const stockage = origineStockage();
  return [
    "default-src 'self'",
    `script-src 'self' 'unsafe-inline'${developpement ? " 'unsafe-eval'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    `img-src 'self' blob: data:${stockage}`,
    "font-src 'self'",
    `connect-src 'self'${stockage}${developpement ? " ws:" : ""}`,
    "frame-src 'self' blob:",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'self'",
    "frame-ancestors 'none'",
  ].join("; ");
}

export function proxy(request: NextRequest): Response {
  if (request.nextUrl.pathname.startsWith("/api/")) {
    if (!SANS_EFFET.has(request.method) && !estMemeOrigine(request)) {
      return Response.json(
        {
          code: "CSRF_REJECTED",
          message:
            "La requête ne provient pas de l'application. Rechargez la page.",
          details: [],
          request_id: null,
          trace_id: null,
        },
        { status: 403, headers: { "Cache-Control": "no-store" } },
      );
    }
    return NextResponse.next();
  }
  const reponse = NextResponse.next();
  reponse.headers.set(
    "Content-Security-Policy",
    politiqueContenu(process.env.NODE_ENV === "development"),
  );
  return reponse;
}

export const config = {
  matcher: ["/((?!_next/static|_next/image|favicon.ico).*)"],
};
