import Link from "next/link";
import { ArrowLeft } from "lucide-react";

/** Sortie des étapes annexes : revenir à la connexion. */
export function LienConnexion() {
  return (
    <Link
      href="/connexion"
      className="inline-flex min-h-11 items-center gap-2 self-start text-small font-semibold text-action underline-offset-4 hover:underline"
    >
      <ArrowLeft aria-hidden="true" className="size-4.5" />
      Retour à la connexion
    </Link>
  );
}
