import type { ReactNode } from "react";
import { APLATS } from "@/components/patterns/aplats";
import {
  grouperPermissions,
  libellePermission,
  type DomainePermissions,
} from "@/features/roles/permissions-lisibles";
import { cn } from "@/lib/utils";

/** Un domaine, de la couleur du cahier où l'on s'en sert. */
export function PuceDomaine({
  domaine,
  nombre,
}: {
  domaine: DomainePermissions;
  /** Combien de droits le rôle y donne. */
  nombre?: number;
}) {
  const { libelle, aplat, icone: Icone } = domaine;
  return (
    <span
      className={cn(
        "inline-flex h-7 items-center gap-1.5 self-start rounded-full pr-3 pl-2 text-caption font-semibold whitespace-nowrap",
        APLATS[aplat],
      )}
    >
      <Icone aria-hidden="true" strokeWidth={2} className="size-4 shrink-0" />
      {libelle}
      {nombre !== undefined ? (
        <span className="font-medium tabular opacity-80">{nombre}</span>
      ) : null}
    </span>
  );
}

/** Ce qu'un rôle ouvre, d'un coup d'œil : ses domaines, rien de plus. */
export function DomainesDuRole({
  permissions,
  libelle,
  className,
}: {
  permissions: readonly string[];
  libelle: string;
  className?: string;
}) {
  return (
    <ul
      aria-label={libelle}
      className={cn("flex flex-wrap gap-1.5", className)}
    >
      {grouperPermissions(permissions, (code) => code).map((domaine) => (
        <li key={domaine.cle}>
          <PuceDomaine domaine={domaine} nombre={domaine.elements.length} />
        </li>
      ))}
    </ul>
  );
}

/** Le détail : domaine par domaine, ce que la personne pourra faire. */
export function DroitsDuRole({
  permissions,
  libelle,
  className,
}: {
  permissions: readonly string[];
  /** Nomme la liste pour les lecteurs d'écran. */
  libelle: string;
  className?: string;
}) {
  return (
    <ul
      aria-label={libelle}
      className={cn(
        "-mb-7 gap-x-10 md:columns-2 xl:columns-3",
        className,
      )}
    >
      {grouperPermissions(permissions, (code) => code).map((domaine) => (
        <li
          key={domaine.cle}
          className="mb-7 flex break-inside-avoid flex-col gap-2.5"
        >
          <span className="-ml-0.5">
            <PuceDomaine domaine={domaine} />
          </span>
          <ul className="flex flex-col gap-2">
            {domaine.elements.map((code) => (
              <li key={code}>
                <Droit code={code} />
              </li>
            ))}
          </ul>
        </li>
      ))}
    </ul>
  );
}

/** La phrase d'abord ; le code, que le support demande, en discret. */
export function Droit({
  code,
  phrase = libellePermission(code),
}: {
  code: string;
  phrase?: ReactNode;
}) {
  return (
    <span className="flex min-w-0 flex-col text-small">
      {phrase ? <span className="font-medium text-texte-1">{phrase}</span> : null}
      <code className="font-mono text-micro break-all text-texte-3">
        {code}
      </code>
    </span>
  );
}
