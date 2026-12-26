import type { ReactNode } from "react";
import { BellRing, FilePen, LockKeyhole, type LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

/* Le cachet de l'école : un disque festonné, dessiné une fois pour toutes. */
const FESTONS = 18;
const CONTOUR = `M${Array.from({ length: FESTONS * 2 }, (_, rang) => {
  const angle = (rang * Math.PI) / FESTONS;
  const rayon = rang % 2 === 0 ? 48 : 43.5;
  return `${(50 + rayon * Math.sin(angle)).toFixed(1)} ${(50 - rayon * Math.cos(angle)).toFixed(1)}`;
}).join("L")}Z`;

/**
 * Cachet apposé quand un bulletin devient officiel : le nombre de documents au
 * centre. Un seul par écran, réservé à la publication.
 */
function Sceau({
  nombre,
  unite,
  className,
}: {
  nombre: number;
  unite: string;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "relative inline-flex size-26 shrink-0 -rotate-6 items-center justify-center text-encre-lilas",
        className,
      )}
    >
      <svg viewBox="0 0 100 100" aria-hidden="true" className="absolute inset-0">
        <path
          d={CONTOUR}
          className="fill-lilas stroke-lilas"
          strokeWidth="3"
          strokeLinejoin="round"
        />
        <circle
          cx="50"
          cy="50"
          r="36.5"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.2"
          strokeDasharray="1.5 2.5"
        />
      </svg>
      <span className="relative flex flex-col items-center">
        <span className="text-heading leading-none font-semibold tabular">
          {nombre}
        </span>
        <span className="text-micro font-semibold">{unite}</span>
      </span>
    </div>
  );
}

/** Une conséquence de la publication, avec son signe. */
function Consequence({
  icone: Icone,
  children,
}: {
  icone: LucideIcon;
  children: ReactNode;
}) {
  return (
    <li className="flex items-start gap-2.5">
      <Icone
        aria-hidden="true"
        strokeWidth={1.75}
        className="mt-0.5 size-4.5 shrink-0 text-texte-1"
      />
      <span>{children}</span>
    </li>
  );
}

/** Ce que publier engage : le nombre sous le cachet, puis les conséquences. */
export function ActeDePublication({
  nombre,
  objet,
  detail,
  children,
}: {
  nombre: number;
  objet: string;
  detail: string;
  /** Réserves propres à ces bulletins : incomplets, version remplacée. */
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-4 pt-1">
      <div className="flex items-center gap-5 rounded-xl bg-structure p-4 md:p-5">
        <Sceau nombre={nombre} unite={nombre > 1 ? "bulletins" : "bulletin"} />
        <div className="flex min-w-0 flex-col gap-0.5">
          <p className="text-headline font-semibold break-words text-texte-1">
            {objet}
          </p>
          <p>{detail}</p>
        </div>
      </div>
      <ul className="flex flex-col gap-2.5">
        <Consequence icone={BellRing}>
          {nombre === 1
            ? "La famille est prévenue et peut le lire aussitôt."
            : "Les familles sont prévenues et peuvent les lire aussitôt."}
        </Consequence>
        <Consequence icone={LockKeyhole}>
          Un bulletin publié ne se modifie plus.
        </Consequence>
        <Consequence icone={FilePen}>
          Une erreur se corrige par un avenant, et les deux versions restent
          consultables.
        </Consequence>
      </ul>
      {children}
    </div>
  );
}
