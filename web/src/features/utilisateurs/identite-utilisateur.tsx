import type { ReactNode } from "react";
import { APLATS, aplatDe } from "@/components/patterns/aplats";
import { Initiales } from "@/components/patterns/initiales";
import { cn } from "@/lib/utils";

/**
 * Un compte sans personne rattachée n'a qu'une adresse. « jean.mukendi@ecole.cd »
 * donne « jean mukendi », de quoi tirer des initiales et une couleur qui restent
 * les mêmes d'un écran à l'autre.
 */
export function nomDepuisEmail(email: string): string {
  const local = email.split("@")[0] ?? "";
  return local.replace(/[._+-]+/g, " ").trim() || email;
}

/** Une personne invitée n'est pas encore là : sa pastille est hachurée. */
function PastilleAttendue({ nom }: { nom: string }) {
  const mots = nom.split(/\s+/);
  const lettres = `${mots[0]?.[0] ?? ""}${mots.length > 1 ? (mots.at(-1)?.[0] ?? "") : ""}`;
  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative inline-flex size-9 shrink-0 items-center justify-center rounded-full text-caption font-semibold uppercase select-none",
        APLATS[aplatDe(nom)],
      )}
    >
      <span className="hachure absolute inset-0 rounded-full opacity-25" />
      <span className="relative">{lettres}</span>
    </span>
  );
}

/** Pastille, adresse et nom s'il est connu, dans une liste. */
export function IdentiteUtilisateur({
  email,
  nom: connu,
  attendue = false,
  children,
}: {
  email: string;
  /** Nom de la personne rattachée au compte. */
  nom?: string | null;
  /** Invitation pas encore acceptée. */
  attendue?: boolean;
  /** Sous l'adresse. */
  children?: ReactNode;
}) {
  const nom = connu ?? nomDepuisEmail(email);
  return (
    <span className="flex min-w-0 items-center gap-3">
      {attendue ? <PastilleAttendue nom={nom} /> : <Initiales nom={nom} />}
      <span className="flex min-w-0 flex-col">
        <span className="font-semibold break-words text-texte-1 [overflow-wrap:anywhere]">
          {connu ?? email}
        </span>
        {connu ? (
          <span className="text-caption font-normal break-words text-texte-2 [overflow-wrap:anywhere]">
            {email}
          </span>
        ) : null}
        {children}
      </span>
    </span>
  );
}
